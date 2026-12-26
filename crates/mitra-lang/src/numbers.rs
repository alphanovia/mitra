//! Numbers (`docs/design/numbers.md`): how much the evidence says, read after
//! judging, never in it. Subjective Logic (Jøsang, 2016) on counts.
//!
//! The takings of one proposition, each voice weighted, add up to `r`
//! runs for it and `s` against: belief `b = r/(r+s+W)`, disbelief
//! `d = s/(r+s+W)`, uncertainty `u = W/(r+s+W)`, expected `b + a·u`,
//! with `W` the prior weight and `a` the base rate (settings). What the
//! model alone says counts nothing: `u = 1`, expected `a`.
//!
//! A piece of the model is believed by the network that holds it
//! (`src/trust.rs`). What a run says at one point, and what goes against
//! a piece, is read from its rests: a rest is as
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
use crate::explain::{Explanation, Source, Verdict, CHECK, COMPILER, LINK, MODEL, SHOWS, VERUS};
use crate::judgement::{Prop, Rests, Taking};
use crate::strength::Strength;
use std::collections::{BTreeMap, BTreeSet};

/// The numbers' settings: each is a choice, none is fixed in the code.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// What a proposition is expected to be with no evidence: 0.5.
    pub base_rate: f64,
    /// How many tests uncertainty weighs as: 2. A statement evidence of
    /// the weight `w` holds is believed `w / (w + W)`.
    pub prior_weight: f64,
    /// What a piece of evidence weighs, by its kind.
    pub weights: Weights,
    /// What one count of a voice weighs, by voice: its kind's when not said.
    pub voices: BTreeMap<String, f64>,
    /// Above this number a piece is firm: 0.70, past one test or one review.
    pub firm: f64,
    /// Above this number a piece is strong: 0.85, past a test and an eval.
    pub strong: f64,
}

/// What a piece of evidence weighs, by its kind (the user's choice,
/// 2026-12-25).
#[derive(Clone, Debug, PartialEq)]
pub struct Weights {
    /// The tests of the code that saw a claim kept: 1.
    pub test: f64,
    /// One voice's review: 1.
    pub review: f64,
    /// The evals run on the system: 2, as they say that it is right and
    /// that it fits what is around it.
    pub eval: f64,
    /// A checker's proof: 10, as it speaks of every input.
    pub proof: f64,
    /// Mitra's compiler, that code it wrote does what the model's body
    /// does: 10, all it compiled one piece of evidence.
    pub compiler: f64,
}

impl Weights {
    /// What a piece of evidence of `kind` weighs.
    pub fn of(&self, kind: Evidence) -> f64 {
        match kind {
            Evidence::Test => self.test,
            Evidence::Review => self.review,
            Evidence::Eval => self.eval,
            Evidence::Proof => self.proof,
            Evidence::Compiler => self.compiler,
        }
    }
}

/// A kind of evidence, which has a weight of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evidence {
    Test,
    Review,
    Eval,
    Proof,
    Compiler,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            base_rate: 0.5,
            prior_weight: 2.0,
            weights: Weights { test: 1.0, review: 1.0, eval: 2.0, proof: 10.0, compiler: 10.0 },
            voices: BTreeMap::new(),
            firm: 0.7,
            strong: 0.85,
        }
    }
}

/// The largest weight a count is read with: beyond it, sums of weights
/// could overflow.
const HEAVIEST: f64 = 1e300;

impl Settings {
    /// These settings within their bounds: a base rate in `[0, 1]`, a
    /// weight a number from 0 up, read as 0 when it is not one.
    pub(crate) fn sane(&self) -> Settings {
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
            weights: Weights {
                test: weight(self.weights.test),
                review: weight(self.weights.review),
                eval: weight(self.weights.eval),
                proof: weight(self.weights.proof),
                compiler: weight(self.weights.compiler),
            },
            firm: self.firm,
            strong: self.strong,
            voices: self
                .voices
                .iter()
                .map(|(v, w)| (v.clone(), weight(*w)))
                .collect(),
        }
    }

    /// What one count of the voice `by` weighs, saying evidence of `kind`.
    pub(crate) fn voice(&self, by: &str, kind: Evidence) -> f64 {
        self.voices.get(by).copied().unwrap_or(self.weights.of(kind))
    }

    /// The word for a number: a name for a range of it, no rule of its own
    /// (the user's choice, 2026-12-24).
    pub fn word(&self, number: f64) -> Strength {
        match number {
            n if n > self.strong => Strength::Strong,
            n if n > self.firm => Strength::Firm,
            _ => Strength::Fragile,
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

/// Counts read by voice, `voices` saying what one weighs, its kind's
/// weight when it does not: a checker's a proof, Mitra's compiler's its own, a person's or an agent's
/// a review, any other a run, of the kind `ran` says. What only we say, a
/// link no one reviewed, weighs nothing, whatever `voices` says.
fn weight(t: &Taking, settings: &Settings, ran: impl Fn(&str) -> Evidence) -> f64 {
    let w = match t.by == LINK || t.by == SHOWS {
        true => 0.0,
        false => settings.voice(
            &t.by,
            match t.by.split(':').next() {
                _ if t.by == CHECK || t.by == VERUS => Evidence::Proof,
                _ if t.by == COMPILER => Evidence::Compiler,
                Some("human" | "agent") => Evidence::Review,
                _ => ran(&t.by),
            },
        ),
    };
    (w * t.count as f64).min(HEAVIEST)
}

/// What the takings of one proposition say, fused: their weighted
/// counts added, for and against, each run weighed as a test.
pub fn fused<'t>(takings: impl IntoIterator<Item = &'t Taking>, settings: &Settings) -> Belief {
    fused_by(takings, settings, |_| Evidence::Test)
}

/// The same, each run weighed as the kind `ran` says its voice is.
fn fused_by<'t>(takings: impl IntoIterator<Item = &'t Taking>, settings: &Settings, ran: impl Fn(&str) -> Evidence) -> Belief {
    let settings = &settings.sane();
    let (mut r, mut s) = (0.0f64, 0.0f64);
    for t in takings {
        match t.value {
            true => r = (r + weight(t, settings, &ran)).min(HEAVIEST),
            false => s = (s + weight(t, settings, &ran)).min(HEAVIEST),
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
    /// The belief of each piece of the model, by what holds it.
    held: BTreeMap<&'e Prop, f64>,
    unsupported: BTreeSet<&'e Prop>,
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
            .map(|(p, ts)| (p, fused_by(ts, settings, |by| explanation.trust.kind_of(by))))
            .collect();
        let mut weighed = explanation.trust.weighed(settings);
        let held = explanation.verdicts.iter().filter_map(|v| Some((&v.prop, weighed.belief(&v.prop)?))).collect();
        Numbers {
            explanation,
            taken,
            held,
            unsupported: explanation.verdicts.iter().filter(|v| v.verdict == Verdict::Unsupported).map(|v| &v.prop).collect(),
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
            .unwrap_or_else(|| fused_by([t], &self.settings, |by| self.explanation.trust.kind_of(by)));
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
        // A rule explain wrote is how it reads evidence, and is none.
        let evidence = |t: &&Taking| !matches!(self.explanation.sources.get(*t), Some(Source::Written | Source::Named));
        rest.iter().filter(evidence).map(|t| self.said(t)).fold(one, times).b
    }

    /// What of a rest against `p` can be wrong and leave `p` standing. That
    /// the code does what the model does is not: a run that breaks a claim
    /// shows the claim broken, and the code that breaks it is why. Against
    /// a tie, the other ties are.
    fn shown(&self, p: &Prop, rest: &BTreeSet<Taking>) -> BTreeSet<Taking> {
        let ties = &self.explanation.trust;
        rest.iter().filter(|t| ties.is_tie(p) || !ties.is_tie(&t.prop)).cloned().collect()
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
        let (belief, disbelief) = self.both(p);
        Belief::of(belief, disbelief, &self.settings)
    }

    /// What is believed for `p`, and against it, each on its own.
    fn both(&self, p: &Prop) -> (f64, f64) {
        let Some((r_for, r_against)) = self.sides(p) else {
            return (self.held.get(p).copied().unwrap_or(0.0), 0.0);
        };
        let belief = match self.held.get(p) {
            Some(b) => *b,
            // What does not stand is believed nothing.
            None if self.unsupported.contains(p) => 0.0,
            // Nor does a rest with something only our own word says.
            None => self.strongest(r_for.iter().filter(|r| r.iter().all(crate::explain::evidenced))).map_or(0.0, |(_, s)| s),
        };
        let against: Vec<BTreeSet<Taking>> = r_against.iter().map(|r| self.shown(p, r)).collect();
        let disbelief = self.strongest(&against).map_or(0.0, |(_, s)| s);
        (belief, disbelief)
    }

    /// How sure the verdict `verdict` of `p` is: that `p` holds, or, when
    /// it is contradicted, that it does not. A contradiction found below
    /// `p` is as sure as what shows it: a claim speaks of every input, so
    /// runs that kept it at others say nothing for the one that broke it.
    /// Where voices speak of `p` itself, those for it count too.
    pub fn confidence(&self, p: &Prop, verdict: &Verdict) -> f64 {
        if !matches!(verdict, Verdict::Contradicted { .. }) {
            return self.prop(p).expected();
        }
        let spoken_of = self.taken.get(p).is_some_and(|o| o.d > 0.0);
        let against = match spoken_of {
            true => self.prop(p),
            false => Belief::of(0.0, self.both(p).1, &self.settings),
        };
        1.0 - against.expected()
    }

    /// The word for how sure an explained piece is; none for another
    /// verdict.
    pub fn strength(&self, p: &Prop, verdict: &Verdict) -> Option<Strength> {
        matches!(verdict, Verdict::Explained).then(|| self.settings.word(self.confidence(p, verdict)))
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
    /// proposition is as it says, all takings of it fused; of a piece the
    /// model says, what holds it when that is more: the item three runs
    /// agreed with is less doubtful than one nobody ran.
    pub fn taking_doubt(&self, t: &Taking) -> f64 {
        if let Some(held) = self.held.get(&t.prop).filter(|_| t.by == MODEL && t.value) {
            let held = Belief::of(*held, 0.0, &self.settings).expected();
            return (1.0 - held.max(self.said(t).expected())).clamp(0.0, 1.0);
        }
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
        let kinds = [(CHECK, 10.0), (VERUS, 10.0), (COMPILER, 10.0), (LINK, 0.0), (SHOWS, 0.0), ("test:t", 1.0), ("human:a", 1.0), ("assumed:else", 1.0)];
        for (by, unsaid) in kinds {
            for count in [0u64, 1, 3, 1000] {
                let t = Taking { prop: Prop::Named("p".into()), value: true, count, by: by.into() };
                let mut settings = Settings::default();
                // weight::kinds, weight::unreviewed
                assert_eq!(weight(&t, &settings, |_| Evidence::Test), unsaid * count as f64, "{by}");
                // weight::kinds
                let ran = if by == "test:t" || by == "assumed:else" { 2.0 } else { unsaid };
                assert_eq!(weight(&t, &settings, |_| Evidence::Eval), ran * count as f64, "{by}");
                // weight::told
                for given in [0.0, 0.5, 9.0] {
                    settings.voices.insert(by.into(), given);
                    let read = if by == LINK || by == SHOWS { 0.0 } else { given };
                    assert_eq!(weight(&t, &settings, |_| Evidence::Eval), read * count as f64, "{by}");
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
                // A piece of the model is believed as the network that holds
                // it says, one that does not stand not at all.
                let of_network = numbers.held.contains_key(p) || numbers.unsupported.contains(p);
                // A rest with something only our own word says holds nothing.
                let evidenced: Rests = o.rests_for().iter().filter(|r| r.iter().all(crate::explain::evidenced)).cloned().collect();
                let against: Rests = o.rests_against().iter().map(|r| numbers.shown(p, r)).collect();
                let read = [(&evidenced, numbers.prop(p).b, !of_network), (&against, numbers.prop(p).d, true)];
                for (rests, says, _) in read.into_iter().filter(|(_, _, by_rests)| *by_rests) {
                    // A conflict past 1 in all is read in proportion.
                    let strongest = |r: &Rests| numbers.strongest(r).map_or(0.0, |(_, s)| s);
                    let holds = if of_network { numbers.held.get(p).copied().unwrap_or(0.0) } else { strongest(&evidenced) };
                    let sum: f64 = holds + strongest(&against);
                    let s = says * sum.max(1.0);
                    let strengths: Vec<f64> = rests.iter().map(|r| numbers.rest(r)).collect();
                    // strongest::largest, strongest::reached
                    assert!(strengths.iter().all(|x| *x <= s + NEAR), "{p:?}: {strengths:?}, {s}");
                    assert!(s == 0.0 || strengths.iter().any(|x| (x - s).abs() < NEAR), "{p:?}: {strengths:?}, {s}");
                    several += usize::from(strengths.len() > 1);
                    // rest::alone: a rule explain wrote is no evidence.
                    let written = |t: &Taking| matches!(e.sources.get(t), Some(Source::Written | Source::Named));
                    for r in rests.iter().filter(|r| r.len() == 1 && !r.iter().any(written)) {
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
                    // One explain wrote to carry a failure up is in no source.
                    let own = match s {
                        Suspect::Taking(one) if !e.sources.contains_key(one) => Some(one),
                        _ => None,
                    };
                    let doubts: Vec<f64> = e.sources.keys().filter(of).chain(own).map(|t| numbers.taking_doubt(t)).collect();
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
