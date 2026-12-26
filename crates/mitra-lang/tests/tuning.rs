//! How good the numbers' settings are, on a shop whose faults are known
//! (the user's design, 2026-12-25: the weights are settings, tuned on how
//! blame and explain do). Not a test of a rule: a measure, printed.
//!
//! - Blame: one fault is planted at a time, in the code, a test, an
//!   eval, a review, a claim or a link, under evidence from thin to rich.
//!   The better the settings, the more often the culprit is listed first.
//! - Explain: codes right and wrong are drawn, evidence of them is taken
//!   as it would be, and each verdict is held against the truth. The
//!   better the settings, the nearer a number is to how often verdicts
//!   with that number are right.
//!
//! `cargo test --release -p mitra-lang --test tuning -- --ignored --nocapture`
//! prints both over a grid of settings; the test run every day holds
//! Mitra's own settings to what they gave when they were chosen.

use mitra_lang::blame::{blame, Blame, Suspect};
use mitra_lang::evidence::Ledger;
use mitra_lang::explain::{explain, Explanation, Verdict};
use mitra_lang::judgement::Prop;
use mitra_lang::numbers::{Numbers, Settings, Weights};
use mitra_lang::print::print_prop;
use mitra_lang::strength::Strength;
use std::collections::BTreeMap;

const TOTAL: &str = "items * 10 + (if items >= 5 { 0 } else { 5 })";
/// The inputs the evals play.
const PLAYED: [i64; 2] = [2, 7];

/// The shop, `claims` saying what `price`, `ship` and `total` give.
fn shop(claims: [&str; 3]) -> String {
    let [price, ship, total] = claims;
    let evals: String = PLAYED.iter().map(|x| format!("test pays_{x} {{ when let r = Shop::total({x}); then r == {}; }} ", Code::RIGHT.total(*x))).collect();
    format!(
        "subject Shop {{
            fn price(items: 0..=9) -> p: integer {{ items * 10 }} where {{ claim tens: p == {price}; }}
            fn ship(items: 0..=9) -> s: integer {{ if items >= 5 {{ 0 }} else {{ 5 }} }} where {{ claim fee: s == ({ship}); }}
            fn total(items: 0..=9) -> t: integer {{ price(items) + ship(items) }} where {{ claim adds: t == {total}; }}
            evals bills {{ {evals} }}
            ensure charged: \"the customer pays the items and shipping\" from (price::tens, ship::fee, total::adds, pays_2, pays_7);
        }}"
    )
}
const CLAIMS: [&str; 3] = ["items * 10", "if items >= 5 { 0 } else { 5 }", TOTAL];
const NAMES: [(&str, &str); 3] = [("price", "tens"), ("ship", "fee"), ("total", "adds")];
const LINK: &str = "review Shop::charged from (Shop::price::tens, Shop::ship::fee, Shop::total::adds, Shop::pays_2, Shop::pays_7)";

/// The code of the shop: which of the ways to write each function it is,
/// 0 the right one.
#[derive(Clone, Copy)]
struct Code([usize; 3]);
/// The ways each function is written wrong.
const WRONG: [usize; 3] = [3, 4, 3];

impl Code {
    const RIGHT: Code = Code([0; 3]);
    fn price(&self, x: i64) -> i64 {
        match self.0[0] {
            0 => x * 10,
            1 => x * 11,
            2 => x * 10 + i64::from(x == 9),
            _ => x * 10 + 1,
        }
    }
    fn ship(&self, x: i64) -> i64 {
        match self.0[1] {
            0 => if x >= 5 { 0 } else { 5 },
            1 => if x > 5 { 0 } else { 5 },
            2 => if x >= 4 { 0 } else { 5 },
            3 => 5,
            _ => 0,
        }
    }
    fn total(&self, x: i64) -> i64 {
        match self.0[2] {
            0 => self.price(x) + self.ship(x),
            1 => self.price(x),
            2 => self.price(x) + self.ship(x) + i64::from(x == 0),
            _ => self.price(x) + 2 * self.ship(x),
        }
    }
    fn call(&self, f: usize, x: i64) -> i64 {
        [Code::price, Code::ship, Code::total][f](self, x)
    }
    /// Whether what `f` gives is right at every input.
    fn right(&self, f: usize) -> bool {
        (0..=9).all(|x| self.call(f, x) == Code::RIGHT.call(f, x))
    }
}

/// A draw of numbers, the same each time (SplitMix64).
struct Draw(u64);
impl Draw {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, p: f64) -> bool {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64 <= p
    }
}

fn run(f: usize, x: i64, gave: i64, by: &str) -> String {
    format!("measure Shop::{} ({x}) -> {gave} by \"test:{by}\";", NAMES[f].0)
}
fn played(x: i64, right: bool) -> String {
    format!("measure when Shop::pays_{x}() then {right} by \"test:pays_{x}\";")
}
fn says(right: bool) -> &'static str {
    if right { "holds" } else { "fails" }
}
fn reviewed(f: usize, right: bool, by: &str) -> String {
    format!("review Shop::{}::{} {} by \"human:{by}\" seeing \"test:read\";", NAMES[f].0, NAMES[f].1, says(right))
}

/// What explain and the store say of a shop.
struct Case {
    ledger: Ledger,
    explained: Explanation,
    blamed: Option<Blame>,
}
fn case(claims: [&str; 3], lines: &[String], to_blame: bool) -> Case {
    let ties = NAMES.iter().map(|(f, _)| format!("tie Shop::{f} at \"src/lib.rs/{f}\";"));
    let ties = ties.chain(PLAYED.iter().map(|x| format!("tie Shop::pays_{x} at \"tests/shop.rs/pays_{x}\";"))).collect::<String>();
    let model = mitra_lang::parse::parse(&shop(claims)).unwrap_or_else(|e| panic!("{e:?}"));
    let m = mitra_lang::store::tied(&model, &ties).unwrap().0;
    let (ledger, refused) = mitra_lang::store::read_store("s", &lines.join("\n"), &m, &m.ties).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(refused.is_empty(), "{refused:?}");
    // The model is right by design: only the evidence is read.
    let settings = mitra_lang::explain::Settings { runs: false, ..Default::default() };
    let explained = explain(&m, &ledger, &settings);
    let blamed = to_blame.then(|| blame(&m, &explained, &Default::default()));
    Case { ledger, explained, blamed }
}

/// `f` of each, on every core.
fn each<T: Sync, U: Send>(of: &[T], f: impl Fn(&T) -> U + Sync) -> Vec<U> {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let part = of.len().div_ceil(cores).max(1);
    std::thread::scope(|s| {
        let parts: Vec<_> = of.chunks(part).map(|c| s.spawn(|| c.iter().map(&f).collect::<Vec<U>>())).collect();
        parts.into_iter().flat_map(|p| p.join().unwrap()).collect()
    })
}

/// A fault planted, and what blame should name.
struct Planted {
    kind: &'static str,
    case: Case,
    /// What the suspect at fault prints as: its voice, or its statement; an
    /// eval judged wrong is its run, or that its code is what the model says.
    culprit: String,
}

/// Every fault, one at a time, under each amount of evidence: how many
/// tests of each function, how many voices reviewed each claim, whether
/// the evals ran, how many voices reviewed the link.
fn planted(most_tests: usize) -> Vec<Planted> {
    let mut out = vec![];
    for (tests, reviews, evals, links) in (0..=most_tests).flat_map(|t| (0..=2).flat_map(move |r| (0..=1).flat_map(move |e| (1..=2).map(move |l| (t, r, e == 1, l))))) {
        // What is written of the code `code`, all of it as it is.
        let written = |code: Code, skip: Option<usize>| {
            let mut lines = vec![];
            for f in 0..3 {
                // Spread over the inputs, the last ones where few mistakes hide.
                for (n, x) in [5, 2, 9].into_iter().take(tests).enumerate() {
                    lines.push(run(f, x, code.call(f, x), &format!("{}_{n}", NAMES[f].0)));
                }
                // The reviewers read the code before the fault came in.
                for by in ["ana", "bo"].into_iter().take(reviews).filter(|_| skip != Some(f)) {
                    lines.push(reviewed(f, true, by));
                }
            }
            if evals {
                lines.extend(PLAYED.iter().map(|x| played(*x, code.total(*x) == Code::RIGHT.total(*x))));
            }
            lines.extend(["cy", "dee"].into_iter().take(links).map(|by| format!("{LINK} holds by \"human:{by}\";")));
            lines
        };
        let mut add = |kind, claims: [&'static str; 3], lines: Vec<String>, culprit: String| out.push((kind, claims, lines, culprit));
        // The code of a function is wrong.
        for f in 0..3 {
            for wrong in 1..=WRONG[f] {
                let mut code = Code::RIGHT;
                code.0[f] = wrong;
                add("code", CLAIMS, written(code, None), format!("Shop::{0} at src/lib.rs/{0}", NAMES[f].0));
            }
        }
        for f in 0..3 {
            // One test says the code gave something else.
            let mut lines = written(Code::RIGHT, None);
            lines.push(run(f, 5, Code::RIGHT.call(f, 5) + 1, "wrong"));
            add("test", CLAIMS, lines, "test:wrong".into());
            // One review says a claim that holds fails.
            let mut lines = written(Code::RIGHT, None);
            lines.push(reviewed(f, false, "wrong"));
            add("review", CLAIMS, lines, "human:wrong".into());
            // The claim says what the function does not give, and no
            // reviewer said it holds.
            let mut claims = CLAIMS;
            claims[f] = "items * 12 + 1";
            add("claim", claims, written(Code::RIGHT, Some(f)), format!("Shop::{}::{}", NAMES[f].0, NAMES[f].1));
        }
        if evals {
            // One eval is judged wrong on a code that is right.
            let mut lines = written(Code::RIGHT, None);
            lines.retain(|l| !l.contains("pays_2()"));
            lines.push(played(2, false));
            add("eval", CLAIMS, lines, "test:pays_2 | Shop::pays_2 at tests/shop.rs/pays_2".into());
        }
        // The claims do not cover the sentence: one who looked says so.
        let mut lines = written(Code::RIGHT, None);
        lines.push("review Shop::charged fails by \"human:eve\" seeing \"test:read\";".into());
        add("link", CLAIMS, lines, "human:cy".into());
    }
    each(&out, |(kind, claims, lines, culprit)| Planted { kind, case: case(*claims, lines, true), culprit: culprit.clone() })
}

/// Where the culprit comes in what blame lists: 1 the first; `None` when
/// it is not listed.
fn place(p: &Planted, settings: &Settings) -> Option<usize> {
    let names = |s: &Suspect| match s {
        Suspect::Measurement(i) => p.case.ledger.measurements[*i].by.clone(),
        Suspect::Review(i) => p.case.ledger.reviews[*i].by.clone(),
        Suspect::Taking(t) => print_prop(&t.prop),
    };
    let ranked = Numbers::of(&p.case.explained, settings).rank(p.case.blamed.as_ref().unwrap());
    ranked.iter().position(|(d, _)| d.suspects.iter().any(|s| p.culprit.split(" | ").any(|c| names(s) == c))).map(|i| i + 1)
}

/// By kind of fault: how many blame saw, how many it named first, the sum
/// of 1 / place.
fn blame_does(planted: &[Planted], settings: &Settings) -> BTreeMap<&'static str, (usize, usize, f64)> {
    let mut out: BTreeMap<&str, (usize, usize, f64)> = BTreeMap::new();
    for p in planted.iter().filter(|p| !p.case.blamed.as_ref().unwrap().diagnoses.is_empty()) {
        let at = place(p, settings);
        let of = out.entry(p.kind).or_default();
        of.0 += 1;
        of.1 += usize::from(at == Some(1));
        of.2 += at.map_or(0.0, |a| 1.0 / a as f64);
    }
    out
}
/// The share named first and the mean of 1 / place, each kind of fault
/// weighing the same.
fn of_all(by_kind: &BTreeMap<&str, (usize, usize, f64)>) -> (f64, f64) {
    let n = by_kind.len() as f64;
    (by_kind.values().map(|k| k.1 as f64 / k.0 as f64).sum::<f64>() / n, by_kind.values().map(|k| k.2 / k.0 as f64).sum::<f64>() / n)
}

/// What is taken as known of the world the evidence comes from. Only the
/// link's is measured: of 147 links of Mitra no one had read, 61 hold.
struct World {
    /// The chance a function is written right.
    code: f64,
    /// The chance the claims cover the sentence.
    link: f64,
    /// The chance a reader misses what is wrong, and says so of what is right.
    misses: f64,
    alarms: f64,
    /// The chance a test says the code gave what it did not.
    wrong_test: f64,
}
const WORLD: World = World { code: 0.5, link: 61.0 / 147.0, misses: 0.3, alarms: 0.05, wrong_test: 0.03 };

/// Shops drawn, and what is true of each: claims, then the promise.
fn drawn(n: usize, world: &World, seed: u64) -> Vec<(Case, BTreeMap<String, bool>)> {
    let mut d = Draw(seed);
    let drawn: Vec<(Vec<String>, BTreeMap<String, bool>)> = (0..n)
        .map(|_| {
            let mut code = Code::RIGHT;
            for f in 0..3 {
                if !d.chance(world.code) {
                    code.0[f] = 1 + d.below(WRONG[f]);
                }
            }
            let covers = d.chance(world.link);
            let mut lines = vec![];
            let says_right = |d: &mut Draw, right: bool| if right { !d.chance(world.alarms) } else { d.chance(world.misses) };
            for f in 0..3 {
                for t in 0..d.below(4) {
                    let x = d.below(10) as i64;
                    let gave = code.call(f, x) + i64::from(d.chance(world.wrong_test));
                    lines.push(run(f, x, gave, &format!("{}_{t}", NAMES[f].0)));
                }
                for by in ["ana", "bo"].into_iter().take(d.below(3)) {
                    let right = says_right(&mut d, code.right(f));
                    lines.push(reviewed(f, right, by));
                }
            }
            if d.chance(0.5) {
                lines.extend(PLAYED.iter().map(|x| played(*x, code.total(*x) == Code::RIGHT.total(*x))));
            }
            for by in ["cy", "dee", "eve"].into_iter().take(d.below(4)) {
                lines.push(format!("{LINK} {} by \"human:{by}\";", says(says_right(&mut d, covers))));
            }
            let mut truth: BTreeMap<String, bool> = NAMES.iter().enumerate().map(|(f, (g, c))| (format!("Shop::{g}::{c}"), code.right(f))).collect();
            truth.insert("Shop::charged".into(), covers && (0..3).all(|f| code.right(f)));
            (lines, truth)
        })
        .collect();
    each(&drawn, |(lines, truth)| (case(CLAIMS, lines, false), truth.clone()))
}

/// Of each verdict given: how sure it said it was, whether it is right,
/// the word, and whether it is a promise's.
fn verdicts(drawn: &[(Case, BTreeMap<String, bool>)], settings: &Settings) -> Vec<(f64, bool, Option<Strength>, bool)> {
    let mut out = vec![];
    for (c, truth) in drawn {
        let numbers = Numbers::of(&c.explained, settings);
        for (at, holds) in truth {
            let p = Prop::Named(at.clone());
            let Some(v) = c.explained.verdicts.iter().find(|v| v.prop == p) else { continue };
            let right = match v.verdict {
                Verdict::Explained => *holds,
                Verdict::Contradicted { .. } => !holds,
                _ => continue,
            };
            out.push((numbers.confidence(&p, &v.verdict), right, numbers.strength(&p, &v.verdict), at == "Shop::charged"));
        }
    }
    out
}
/// How far the numbers are from the truth: the mean of (number − right)².
fn off(v: &[(f64, bool, Option<Strength>, bool)]) -> f64 {
    v.iter().map(|(n, right, ..)| (n - f64::from(u8::from(*right))).powi(2)).sum::<f64>() / v.len() as f64
}
fn share(v: &[&(f64, bool, Option<Strength>, bool)]) -> String {
    let n = v.len();
    match n {
        0 => "none".into(),
        _ => format!("{n} said {:.2}, right {:.2}", v.iter().map(|x| x.0).sum::<f64>() / n as f64, v.iter().filter(|x| x.1).count() as f64 / n as f64),
    }
}

fn weighing(prior_weight: f64, review: f64, eval: f64) -> Settings {
    Settings { prior_weight, weights: Weights { test: 1.0, review, eval, ..Settings::default().weights }, ..Settings::default() }
}
fn told(planted: &[Planted], drawn: &[(Case, BTreeMap<String, bool>)], s: &Settings) {
    let by_kind = blame_does(planted, s);
    for (kind, (n, first, places)) in &by_kind {
        println!("  blame, a wrong {kind:<7} seen {n:>3}, first {:.2}, 1/place {:.2}", *first as f64 / *n as f64, places / *n as f64);
    }
    let v = verdicts(drawn, s);
    for (what, promise) in [("claims", false), ("promises", true)] {
        let of = |w: Option<Strength>| v.iter().filter(|x| x.3 == promise && x.2 == w).collect::<Vec<_>>();
        for (word, w) in [("fragile", Some(Strength::Fragile)), ("firm", Some(Strength::Firm)), ("strong", Some(Strength::Strong)), ("contradicted", None)] {
            println!("  explain, {what:<8} {word:<12} {}", share(&of(w)));
        }
    }
}

/// Mitra's own settings do as they did when they were chosen
/// (2026-12-25): the culprit is mostly first, and of the claims explained
/// the share that is right grows with the word, near the number said.
#[test]
fn mitra_s_own_settings_do_as_when_chosen() {
    let settings = Settings::default();
    let by_kind = blame_does(&planted(1), &settings);
    for (kind, least) in [("claim", 0.6), ("code", 0.55), ("eval", 0.9), ("link", 0.2), ("review", 0.5), ("test", 0.5)] {
        let (seen, first, _) = by_kind[kind];
        assert!(first as f64 >= least * seen as f64, "a wrong {kind}: first {first} of {seen}");
    }
    let v = verdicts(&drawn(600, &WORLD, 3), &settings);
    let mut before = 0.0;
    for word in [Strength::Fragile, Strength::Firm, Strength::Strong] {
        let of: Vec<_> = v.iter().filter(|x| !x.3 && x.2 == Some(word)).collect();
        let n = of.len() as f64;
        let (said, right) = (of.iter().map(|x| x.0).sum::<f64>() / n, of.iter().filter(|x| x.1).count() as f64 / n);
        assert!(n > 50.0 && right > before && (said - right).abs() < 0.12, "{word}: {n} said {said:.2}, right {right:.2}");
        before = right;
    }
}

#[test]
#[ignore = "a measure to tune the settings by, not a rule: prints a table"]
fn settings_compared() {
    let planted = planted(3);
    let drawn = drawn(3000, &WORLD, 1);
    println!("Mitra's own settings:");
    told(&planted, &drawn, &Settings::default());
    for (name, world) in [("most code is right", World { code: 0.8, link: 0.8, ..WORLD }), ("readers miss half", World { misses: 0.5, ..WORLD })] {
        println!("where {name}:");
        told(&[], &self::drawn(1500, &world, 2), &Settings::default());
    }
    println!("prior review eval | blame first 1/place | off: explained, contradicted");
    let mut rows = vec![];
    for prior in [0.5, 1.0, 1.5, 2.0, 3.0] {
        for review in [0.5, 1.0, 1.5, 2.0] {
            for eval in [1.0, 2.0, 3.0] {
                let s = weighing(prior, review, eval);
                let (first, places) = of_all(&blame_does(&planted, &s));
                let (shown, broken): (Vec<_>, Vec<_>) = verdicts(&drawn, &s).into_iter().partition(|v| v.2.is_some());
                rows.push((off(&shown), off(&broken), first, places, prior, review, eval));
            }
        }
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (shown, broken, first, places, prior, review, eval) in rows {
        println!("{prior:>5} {review:>6} {eval:>4} | {first:>11.3} {places:>7.3} | {shown:.4} {broken:.4}");
    }
}
