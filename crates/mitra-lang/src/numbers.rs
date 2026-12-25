//! Numbers (`docs/design/numbers.md`): how much the evidence says, read after
//! judging, never in it. Subjective Logic (Jøsang, 2016) on counts.
//!
//! The takings of one proposition, each voice weighted, add up to `r`
//! runs for it and `s` against: belief `b = r/(r+s+W)`, disbelief
//! `d = s/(r+s+W)`, uncertainty `u = W/(r+s+W)`, expected `b + a·u`,
//! with `W` the prior weight and `a` the base rate (settings). What the
//! model alone says counts nothing: `u = 1`, expected `a`.
//!
//! A proposition judgement gave is read from its rests: a rest is as
//! strong as the belief that all its takings hold, by Subjective
//! Logic's multiplication (each taking its proposition's opinion, or
//! its negation's when taken false), and the proposition as its
//! strongest rest for, and against. So one operation everywhere: a
//! product along a rest, the largest across rests, and `!p` swaps them,
//! as judgement already does. The product reads takings as independent.
//!
//! Blame ranks by doubt: a taking is wrong with what is left of the
//! chance its proposition is as it says; a measurement or a review with
//! its most doubtful taking; a diagnosis with the product of its
//! mistakes', suspects that make one same statement being one.

use crate::blame::{mistakes, Blame, Diagnosis, Suspect};
use crate::explain::{Explanation, Source, CHECK, LINK, PATH, SHOWS, VERUS};
use crate::judgement::{Prop, Rests, Taking};
use std::collections::{BTreeMap, BTreeSet};

/// The numbers' settings: each is a choice, none is fixed in the code.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// What a proposition is expected to be with no evidence: 0.5.
    pub base_rate: f64,
    /// How many runs uncertainty weighs as: 2.
    pub prior_weight: f64,
    /// How many runs one count of Mitra's checker (`machine:mitra-check`),
    /// and of Verus on the code written (`machine:verus`),
    /// is: 1,000. It finds the same each time it checks, so one check
    /// weighs more than one run of a test, and it stays a suspect.
    pub checker: f64,
    /// How many runs a link no one reviewed is (`assumed:link`): 0.5.
    /// Less than one run of a test: it is only the model's word, taken
    /// so that what rests on it can be said, assumed.
    pub link: f64,
    /// How many runs one count of a voice is, by voice: 1 when not said.
    pub voices: BTreeMap<String, f64>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            base_rate: 0.5,
            prior_weight: 2.0,
            checker: 1000.0,
            link: 0.5,
            voices: BTreeMap::new(),
        }
    }
}

/// The largest weight a count is read with: beyond it, sums of weights
/// could overflow.
const HEAVIEST: f64 = 1e300;

impl Settings {
    /// These settings within their bounds: a base rate in `[0, 1]`, a
    /// weight a number from 0 up, read as 0 when it is not one.
    fn sane(&self) -> Settings {
        let weight = |w: f64| match w.is_nan() {
            true => 0.0,
            false => w.clamp(0.0, HEAVIEST),
        };
        Settings {
            base_rate: match self.base_rate.is_nan() {
                true => 0.5,
                false => self.base_rate.clamp(0.0, 1.0),
            },
            prior_weight: weight(self.prior_weight),
            checker: weight(self.checker),
            link: weight(self.link),
            voices: self
                .voices
                .iter()
                .map(|(v, w)| (v.clone(), weight(*w)))
                .collect(),
        }
    }
}

/// An opinion in numbers (Subjective Logic): belief `b`, disbelief `d`
/// and uncertainty `u` add to 1; `a` is the base rate, what is expected
/// with no evidence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Belief {
    pub b: f64,
    pub d: f64,
    pub u: f64,
    pub a: f64,
}

impl Belief {
    /// From a belief and a disbelief: when they add to more than 1 (a
    /// conflict), each in proportion, with no uncertainty left.
    fn of(belief: f64, disbelief: f64, settings: &Settings) -> Belief {
        let total = belief + disbelief;
        let (b, d) = match total > 1.0 {
            true => (belief / total, disbelief / total),
            false => (belief, disbelief),
        };
        Belief {
            b,
            d,
            u: (1.0 - b - d).max(0.0),
            a: settings.base_rate,
        }
    }

    /// What the opinion expects: its belief, and its uncertainty read at
    /// the base rate.
    pub fn expected(&self) -> f64 {
        self.b + self.a * self.u
    }
}

/// `x` and `y` both hold: Subjective Logic's binomial multiplication.
fn times(x: Belief, y: Belief) -> Belief {
    let k = 1.0 - x.a * y.a;
    let (b, u) = match k > 0.0 {
        true => (
            x.b * y.b + ((1.0 - x.a) * y.a * x.b * y.u + x.a * (1.0 - y.a) * x.u * y.b) / k,
            x.u * y.u + ((1.0 - y.a) * x.b * y.u + (1.0 - x.a) * x.u * y.b) / k,
        ),
        // Both certain to hold with no evidence: the plain product.
        false => (x.b * y.b, x.u * y.u + x.b * y.u + x.u * y.b),
    };
    Belief {
        b,
        d: x.d + y.d - x.d * y.d,
        u,
        a: x.a * y.a,
    }
}

/// Counts read by voice: a checker's or a prover's by `checker`, a link's by
/// `link`, unless `voices`
/// says otherwise.
fn weight(t: &Taking, settings: &Settings) -> f64 {
    let w = match settings.voices.get(&t.by) {
        Some(w) => *w,
        None if t.by == CHECK || t.by == VERUS => settings.checker,
        None if t.by == LINK || t.by == PATH || t.by == SHOWS => settings.link,
        None => 1.0,
    };
    (w * t.count as f64).min(HEAVIEST)
}

/// What the takings of one proposition say, fused: their weighted
/// counts added, for and against.
pub fn fused<'t>(takings: impl IntoIterator<Item = &'t Taking>, settings: &Settings) -> Belief {
    let settings = &settings.sane();
    let (mut r, mut s) = (0.0f64, 0.0f64);
    for t in takings {
        match t.value {
            true => r = (r + weight(t, settings)).min(HEAVIEST),
            false => s = (s + weight(t, settings)).min(HEAVIEST),
        }
    }
    let all = r + s + settings.prior_weight;
    match all > 0.0 {
        true => Belief::of(r / all, s / all, settings),
        false => Belief::of(0.0, 0.0, settings),
    }
}

/// The numbers of an explanation: each proposition taken, fused.
pub struct Numbers<'e> {
    explanation: &'e Explanation,
    taken: BTreeMap<&'e Prop, Belief>,
    settings: Settings,
}

impl<'e> Numbers<'e> {
    pub fn of(explanation: &'e Explanation, settings: &Settings) -> Numbers<'e> {
        let mut by_prop: BTreeMap<&Prop, Vec<&Taking>> = BTreeMap::new();
        for t in explanation.sources.keys() {
            by_prop.entry(&t.prop).or_default().push(t);
        }
        let taken = by_prop
            .into_iter()
            .map(|(p, ts)| (p, fused(ts, settings)))
            .collect();
        Numbers {
            explanation,
            taken,
            settings: settings.sane(),
        }
    }

    /// The sets `p` follows true from, and false from: of `!p`, those of
    /// `p` swapped, since explain keeps a negation with what it negates.
    fn sides(&self, p: &Prop) -> Option<(&'e Rests, &'e Rests)> {
        match p {
            Prop::Not(x) => self.sides(x).map(|(f, a)| (a, f)),
            _ => {
                let o = self.explanation.opinions.get(p)?;
                Some((o.rests_for(), o.rests_against()))
            }
        }
    }

    /// What a taking says, in numbers: its proposition's opinion, all
    /// its takings fused; or that of its negation when it is taken false.
    fn said(&self, t: &Taking) -> Belief {
        let o = self
            .taken
            .get(&t.prop)
            .copied()
            .unwrap_or_else(|| fused([t], &self.settings));
        match t.value {
            true => o,
            false => Belief {
                b: o.d,
                d: o.b,
                u: o.u,
                a: 1.0 - o.a,
            },
        }
    }

    /// How strong a rest is: the belief that all its takings hold, by
    /// Subjective Logic's multiplication (Jøsang and McAnally, 2005),
    /// which keeps what uncertainty says where a plain product of
    /// beliefs would give 0 for anything only the model says.
    pub fn rest(&self, rest: &BTreeSet<Taking>) -> f64 {
        let one = Belief {
            b: 1.0,
            d: 0.0,
            u: 0.0,
            a: 1.0,
        };
        rest.iter().map(|t| self.said(t)).fold(one, times).b
    }

    /// The strongest of these rests, and how strong.
    fn strongest<'r>(
        &self,
        rests: impl IntoIterator<Item = &'r BTreeSet<Taking>>,
    ) -> Option<(&'r BTreeSet<Taking>, f64)> {
        rests
            .into_iter()
            .map(|r| (r, self.rest(r)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The numbers of `p`, from what judging gave of it: its strongest
    /// rest for, and against. Nothing known: uncertainty 1.
    pub fn prop(&self, p: &Prop) -> Belief {
        let Some((r_for, r_against)) = self.sides(p) else {
            return Belief::of(0.0, 0.0, &self.settings);
        };
        let belief = self.strongest(r_for).map_or(0.0, |(_, s)| s);
        let disbelief = self.strongest(r_against).map_or(0.0, |(_, s)| s);
        Belief::of(belief, disbelief, &self.settings)
    }

    /// The strongest rest for `p`, and against.
    pub fn strongest_rests(
        &self,
        p: &Prop,
    ) -> (Option<&'e BTreeSet<Taking>>, Option<&'e BTreeSet<Taking>>) {
        let Some((r_for, r_against)) = self.sides(p) else {
            return (None, None);
        };
        (
            self.strongest(r_for).map(|(r, _)| r),
            self.strongest(r_against).map(|(r, _)| r),
        )
    }

    /// The chance a taking is wrong: what is left of the chance its
    /// proposition is as it says, all takings of it fused.
    pub fn taking_doubt(&self, t: &Taking) -> f64 {
        (1.0 - self.said(t).expected()).clamp(0.0, 1.0)
    }

    /// The chance a suspect is wrong: of a measurement or a review, its
    /// most doubtful taking (what one run says is not independent, so
    /// its takings are not multiplied).
    pub fn doubt(&self, s: &Suspect) -> f64 {
        let takings: Vec<&Taking> = match s {
            Suspect::Taking(t) => vec![t],
            Suspect::Measurement(i) => self.of_source(Source::Measurement(*i)),
            Suspect::Review(i) => self.of_source(Source::Review(*i)),
        };
        takings
            .iter()
            .map(|t| self.taking_doubt(t))
            .fold(0.0, f64::max)
    }

    fn of_source(&self, source: Source) -> Vec<&'e Taking> {
        self.explanation
            .sources
            .iter()
            .filter(|(_, s)| **s == source)
            .map(|(t, _)| t)
            .collect()
    }

    /// The chance every mistake of a diagnosis was made: suspects that
    /// make one same statement, a tie and its review, are one mistake, as
    /// doubtful as the most doubtful of them.
    pub fn diagnosis_doubt(&self, d: &Diagnosis) -> f64 {
        let one = |m: &BTreeSet<&Suspect>| m.iter().map(|s| self.doubt(s)).fold(0.0, f64::max);
        mistakes(self.explanation, &d.suspects).iter().map(one).product()
    }

    /// Blame's diagnoses, the most doubtful first; of two as doubtful, the
    /// one with the link nearest the promise that failed, then as blame
    /// ranked them.
    pub fn rank(&self, blame: &Blame) -> Vec<(Diagnosis, f64)> {
        let mut ranked: Vec<(usize, Diagnosis, f64)> = blame
            .diagnoses
            .iter()
            .enumerate()
            .map(|(i, d)| (i, d.clone(), self.diagnosis_doubt(d)))
            .collect();
        // As doubtful up to rounding: a product read in another order.
        let rounded = |x: f64| (x * 1e9).round();
        let away = |d: &Diagnosis| d.away.unwrap_or(usize::MAX);
        ranked.sort_by(|a, b| {
            let doubt = rounded(b.2).total_cmp(&rounded(a.2));
            doubt.then(away(&a.1).cmp(&away(&b.1))).then(a.0.cmp(&b.0))
        });
        ranked.into_iter().map(|(_, d, x)| (d, x)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `experiments/verus/times.rs` proves of the formula, on exact
    /// numbers, checked of the code on `f64`: the product of two opinions
    /// is one, each part from 0 to 1 and the three adding to 1.
    #[test]
    fn a_product_stays_an_opinion() {
        const NEAR: f64 = 1e-12;
        let tenth = |n: i32| f64::from(n) / 10.0;
        let mut every = vec![];
        for b in 0..=10 {
            for d in 0..=10 - b {
                for a in 0..=10 {
                    every.push(Belief { b: tenth(b), d: tenth(d), u: tenth(10 - b - d), a: tenth(a) });
                }
            }
        }
        for x in &every {
            for y in &every {
                let z = times(*x, *y);
                for part in [z.b, z.d, z.u, z.a] {
                    assert!((-NEAR..=1.0 + NEAR).contains(&part), "{x:?} times {y:?} is {z:?}");
                }
                assert!((z.b + z.d + z.u - 1.0).abs() < NEAR, "{x:?} times {y:?} is {z:?}");
            }
        }
    }

    /// The claims of `opinion` and `fused` in src/numbers.mitra, on `f64`:
    /// belief, disbelief and uncertainty add to 1, and what is expected
    /// lies from 0 to 1, whatever the counts, the weights and the base
    /// rate, those no settings should hold among them.
    #[test]
    fn an_opinion_adds_to_one_and_expects_a_rate() {
        const NEAR: f64 = 1e-12;
        let tenth = |n: i32| f64::from(n) / 10.0;
        let (mut conflicts, mut unknown) = (0, 0);
        for (b, d, a) in (-20..=20).flat_map(|b| (-20..=20).flat_map(move |d| (0..=10).map(move |a| (tenth(b), tenth(d), tenth(a))))) {
            let o = Belief::of(b, d, &Settings { base_rate: a, ..Settings::default() });
            // opinion::sums_to_one
            assert!((o.b + o.d + o.u - 1.0).abs() < NEAR, "{b} {d} {a}: {o:?}");
            // opinion::in_unit
            assert!(b < 0.0 || d < 0.0 || (-NEAR..=1.0 + NEAR).contains(&o.expected()), "{b} {d} {a}: {o:?}");
            conflicts += usize::from(b + d > 1.0);
        }
        let taking = |value, count| Taking { prop: Prop::Named("p".into()), value, count, by: "test:t".into() };
        let counts = [0, 1, 2, 97, u64::MAX];
        let weights = [-1.0, 0.0, 0.5, 2.0, 1e300, f64::INFINITY, f64::NAN];
        for (r, s) in counts.iter().flat_map(|r| counts.iter().map(move |s| (*r, *s))) {
            for (prior_weight, voice) in weights.iter().flat_map(|p| weights.iter().map(move |v| (*p, *v))) {
                for base_rate in [-1.0, 0.0, 0.25, 0.5, 1.0, 7.0] {
                    let settings = Settings { base_rate, prior_weight, voices: [("test:t".to_string(), voice)].into(), ..Settings::default() };
                    let o = fused(&[taking(true, r), taking(false, s)], &settings);
                    // fused::clean_rate
                    assert!((-NEAR..=1.0 + NEAR).contains(&o.expected()), "{r} {s} {settings:?}: {o:?}");
                    // fused::nothing_known
                    if (r == 0 && s == 0) || voice <= 0.0 {
                        assert!(!(0.0..=1.0).contains(&base_rate) || (o.expected() - base_rate).abs() < NEAR, "{r} {s} {settings:?}: {o:?}");
                        unknown += 1;
                    }
                }
            }
        }
        assert!(conflicts > 1000 && unknown > 1000, "{conflicts} {unknown}");
    }

    /// The claims of `weight` in src/numbers.mitra: each kind of voice, with
    /// a weight of its own in the settings and without.
    #[test]
    fn a_voice_weighs_as_the_settings_say() {
        let kinds = [(CHECK, 700.0), (VERUS, 700.0), (LINK, 0.25), (PATH, 0.25), (SHOWS, 0.25), ("test:t", 1.0), ("human:a", 1.0), ("assumed:else", 1.0)];
        for (by, unsaid) in kinds {
            for count in [0u64, 1, 3, 1000] {
                let t = Taking { prop: Prop::Named("p".into()), value: true, count, by: by.into() };
                let mut settings = Settings { checker: 700.0, link: 0.25, ..Settings::default() };
                // weight::trusted, weight::unreviewed
                assert_eq!(weight(&t, &settings), unsaid * count as f64, "{by}");
                // weight::told
                for given in [0.0, 0.5, 9.0] {
                    settings.voices.insert(by.into(), given);
                    assert_eq!(weight(&t, &settings), given * count as f64, "{by}");
                }
            }
        }
    }

    /// The claims of `strongest`, `rest`, `doubt` and `diagnosis_doubt` in
    /// src/numbers.mitra, at every proposition, taking and diagnosis of
    /// models with one rest and several, conflicts and none.
    #[test]
    fn numbers_are_the_strongest_and_the_most_doubtful() {
        use crate::{blame::blame, check::check, explain::explain, parse::parse, store};
        const NEAR: f64 = 1e-12;
        const DIV: &str = "subject c { fn div(a: 0..=9, b: 0..=9) -> q: 0..=9 { if b == 0 { 0 } else { a / b } } where { claim least: q <= a; claim small: q <= 9; } ensure divides: \"div gives a / b rounded down\" from (div::least, div::small); ensure beside: \"div stays small\" from (div::small) | (divides); }";
        const TIE: &str = "tie c::div at \"src/lib.rs/div\";";
        let stores = [
            String::new(),
            format!("{TIE} measure c::div (6, 2) -> 3 by \"test:a\";"),
            format!("{TIE} measure c::div (6, 2) -> 4 by \"test:a\"; measure c::div (6, 2) -> 4 by \"test:c\"; measure c::div (6, 2) -> 3 count 6 by \"test:b\"; review c::div holds by \"human:a\";"),
            "review c::div::least holds by \"human:a\" seeing \"test:t\"; review c::div::small fails by \"human:b\" seeing \"test:t\"; review c::div::small holds by \"human:c\" seeing \"test:t\"; review c::divides from holds by \"human:a\"; review c::beside holds by \"human:c\" seeing \"test:t\";".to_string(),
            "review c::divides fails by \"human:a\" seeing \"test:t\"; review c::div::least holds by \"human:b\" seeing \"test:t\"; review c::div::small holds by \"human:b\" seeing \"test:t\"; review c::beside from (c::div::small) holds by \"human:a\";".to_string(),
            format!("{TIE} measure c::div (6, 2) -> 4 by \"test:a\"; measure c::div (6, 2) -> 3 count 6 by \"test:b\";"),
        ];
        let (mut several, mut lone, mut most, mut single) = (0, 0, 0, 0);
        for written in &stores {
            let (m, _) = store::tied(&parse(DIV).unwrap(), written).unwrap();
            assert_eq!(check(&m), vec![]);
            let (ledger, refused): (_, Vec<_>) = store::read_store("s", written, &m, &m.ties).unwrap();
            assert!(refused.is_empty(), "{refused:?}");
            let e = explain(&m, &ledger, &Default::default());
            let numbers = Numbers::of(&e, &Settings::default());
            for (p, o) in &e.opinions {
                for (rests, says) in [(o.rests_for(), numbers.prop(p).b), (o.rests_against(), numbers.prop(p).d)] {
                    // A conflict past 1 in all is read in proportion.
                    let sum: f64 = [o.rests_for(), o.rests_against()].map(|r| numbers.strongest(r).map_or(0.0, |(_, s)| s)).iter().sum();
                    let s = says * sum.max(1.0);
                    let strengths: Vec<f64> = rests.iter().map(|r| numbers.rest(r)).collect();
                    // strongest::largest, strongest::reached
                    assert!(strengths.iter().all(|x| *x <= s + NEAR), "{p:?}: {strengths:?}, {s}");
                    assert!(s == 0.0 || strengths.iter().any(|x| (x - s).abs() < NEAR), "{p:?}: {strengths:?}, {s}");
                    several += usize::from(strengths.len() > 1);
                    for r in rests.iter().filter(|r| r.len() == 1) {
                        // rest::alone
                        assert!((numbers.rest(r) - numbers.said(r.first().unwrap()).b).abs() < NEAR, "{r:?}");
                        lone += 1;
                    }
                }
            }
            for (d, doubt) in numbers.rank(&blame(&m, &e, &Default::default())) {
                for s in &d.suspects {
                    let of = |t: &&Taking| match s {
                        Suspect::Taking(one) => *t == one,
                        Suspect::Measurement(i) => e.sources[*t] == Source::Measurement(*i),
                        Suspect::Review(i) => e.sources[*t] == Source::Review(*i),
                    };
                    let doubts: Vec<f64> = e.sources.keys().filter(of).map(|t| numbers.taking_doubt(t)).collect();
                    // doubt::largest
                    assert!(!doubts.is_empty() && doubts.iter().all(|x| *x <= numbers.doubt(s)), "{s:?}: {doubts:?}");
                    most += usize::from(doubts.len() > 1);
                }
                if let [one] = d.suspects.iter().collect::<Vec<_>>()[..] {
                    // diagnosis_doubt::alone
                    assert!((doubt - numbers.doubt(one)).abs() < NEAR, "{d:?}");
                    single += 1;
                }
            }
        }
        assert!(several > 3 && lone > 3 && most > 3 && single > 3, "{several} {lone} {most} {single}");
    }
}
