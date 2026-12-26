//! What a run says, as JSON for another program to read (`--json FILE`,
//! ouivibe's 13): the counts of the last lines, and each statement,
//! finding and ask, by name. The keys are documented in
//! docs/reference/8-commands.md; one is added, never renamed quietly.

use mitra_lang::catalogue::{Ask, Error, Finding};
use mitra_lang::columns::Said;
use mitra_lang::explain::{Explanation, Ladder, Verdict};
use mitra_lang::judgement::Prop;
use mitra_lang::numbers::Numbers;
use mitra_lang::store::ReaderFinding;
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};

/// A JSON value.
pub enum Json {
    Null,
    Bool(bool),
    Count(usize),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Object(Vec<(&'static str, Json)>),
}

pub fn text(t: impl ToString) -> Json {
    Json::Text(t.to_string())
}

impl Display for Json {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        match self {
            Json::Null => f.write_str("null"),
            Json::Bool(b) => write!(f, "{b}"),
            Json::Count(n) => write!(f, "{n}"),
            Json::Number(n) if n.is_finite() => write!(f, "{n}"),
            Json::Number(_) => f.write_str("null"),
            Json::Text(t) => quoted(f, t),
            Json::List(items) => {
                f.write_str("[")?;
                for (k, item) in items.iter().enumerate() {
                    write!(f, "{}{item}", if k > 0 { "," } else { "" })?;
                }
                f.write_str("]")
            }
            Json::Object(fields) => {
                f.write_str("{")?;
                for (k, (name, value)) in fields.iter().enumerate() {
                    write!(f, "{}\"{name}\":{value}", if k > 0 { "," } else { "" })?;
                }
                f.write_str("}")
            }
        }
    }
}

fn quoted(f: &mut Formatter, t: &str) -> std::fmt::Result {
    f.write_str("\"")?;
    for c in t.chars() {
        match c {
            '"' => f.write_str("\\\"")?,
            '\\' => f.write_str("\\\\")?,
            '\n' => f.write_str("\\n")?,
            c if (c as u32) < 0x20 => write!(f, "\\u{:04x}", c as u32)?,
            c => write!(f, "{c}")?,
        }
    }
    f.write_str("\"")
}

fn finding(f: &Finding) -> Json {
    Json::Object(vec![("code", text(f.code)), ("at", text(&f.at)), ("message", text(&f.message))])
}

/// What refuses the model or the evidence, as a finding is written.
pub fn error(e: &Error) -> Json {
    Json::Object(vec![("code", text(e.code)), ("at", text(&e.at)), ("message", text(&e.message))])
}

fn read(f: &ReaderFinding) -> Json {
    Json::Object(vec![("code", text(f.code)), ("file", text(&f.file)), ("line", Json::Count(f.line)), ("message", text(&f.message))])
}

fn ask(a: &Ask) -> Json {
    Json::Object(vec![
        ("code", text(a.code)),
        ("at", text(&a.at)),
        ("message", text(&a.message)),
        ("line", text(&a.line)),
        ("blocking", Json::Bool(a.blocking)),
    ])
}

fn share((done, all): (usize, usize)) -> Json {
    Json::Object(vec![("done", Json::Count(done)), ("all", Json::Count(all))])
}

/// `mitra check`: the comparisons, and what it found.
pub fn check(model: &str, comparisons: usize, hold: usize, open: usize, errors: &[Error], findings: &[Finding]) -> Json {
    Json::Object(vec![
        ("command", text("check")),
        ("model", text(model)),
        ("well_formed", Json::Bool(errors.is_empty())),
        ("comparisons", Json::Count(comparisons)),
        ("hold", Json::Count(hold)),
        ("left_to_the_system", Json::Count(open)),
        ("errors", Json::List(errors.iter().map(error).collect())),
        ("findings", Json::List(findings.iter().map(finding).collect())),
    ])
}

/// `mitra explain`: the ladder, the counts, each proposition's verdict on
/// the system, each statement's on the model, the findings and the asks.
pub fn explain(model: &str, says: &BTreeMap<String, String>, e: &Explanation, n: &Numbers, ladder: &Ladder, errors: &[Error], found: &[ReaderFinding]) -> Json {
    let word = |v: &Verdict| match v {
        Verdict::Explained => "explained",
        Verdict::Assumed => "assumed",
        Verdict::Contradicted { .. } => "contradicted",
        Verdict::Unsupported => "unsupported",
    };
    let count = |w: &str| Json::Count(e.verdicts.iter().filter(|v| word(&v.verdict) == w).count());
    let waiting = e.waiting.len();
    let propositions = e.verdicts.iter().map(|v| {
        let b = n.prop(&v.prop);
        let strength = e.strengths.iter().find(|s| v.prop == Prop::Named(s.at.to_string()));
        Json::Object(vec![
            ("at", text(&v.at)),
            ("says", text(mitra_lang::print::print_prop(&v.prop))),
            ("verdict", text(word(&v.verdict))),
            ("strength", n.strength(&v.prop, &v.verdict).map_or(Json::Null, |s| text(&s))),
            ("weakest", strength.and_then(|s| s.weakest.as_ref()).map_or(Json::Null, |(n, b)| Json::Object(vec![("piece", text(n)), ("confidence", Json::Number(*b))]))),
            ("missing", Json::List(strength.map(|s| s.missing().iter().map(text).collect()).unwrap_or_default())),
            ("confidence", Json::Number(n.confidence(&v.prop, &v.verdict))),
            ("belief", Json::Number(b.b)),
            ("disbelief", Json::Number(b.d)),
            ("uncertainty", Json::Number(b.u)),
        ])
    });
    let statements = e.model.columns.iter().map(|c| {
        let (said, why) = match &c.said {
            Said::Proved => ("proved", String::new()),
            Said::Read { why, .. } => ("read", why.clone()),
            Said::Contradicted { why } => ("contradicted", why.clone()),
            Said::Reviewed => ("reviewed", String::new()),
            Said::Unknown { why } => ("unknown", why.clone()),
        };
        Json::Object(vec![
            ("at", text(&c.at)),
            ("verdict", text(said)),
            ("why", text(why)),
            ("by", Json::List(c.by.iter().map(text).collect())),
            ("cases", c.cases.as_ref().map_or(Json::Null, |k| share((k.measured, k.read)))),
            ("lent", Json::Bool(c.lent)),
            ("compiled", Json::Bool(c.compiled)),
        ])
    });
    let (contradicted, contradicted_model) = ladder.contradicted;
    let rungs = ladder.rungs();
    let stands = rungs.iter().take_while(|(_, done)| *done).count();
    let rung = |k: usize| rungs.get(k).map_or(Json::Null, |(s, _)| text(s.split([':', ' ']).next().unwrap_or_default()));
    Json::Object(vec![
        ("command", text("explain")),
        ("model", text(model)),
        (
            "ladder",
            Json::Object(vec![
                ("stands_on", if stands == 0 { Json::Null } else { rung(stands - 1) }),
                ("next", rung(stands)),
                ("refused", Json::Count(ladder.refused)),
                ("tests", ladder.tests.map_or(Json::Null, |(ran, failed)| Json::Object(vec![("ran", Json::Count(ran)), ("failed", Json::Count(failed)), ("ignored", Json::Count(ladder.ignored))]))),
                // (`null` when the prover did not run)
                ("unproved", ladder.unproved.map_or(Json::Null, Json::Count)),
                ("contradicted", Json::Object(vec![("system", Json::Count(contradicted)), ("model", Json::Count(contradicted_model))])),
                ("cases", share(ladder.cases)),
                ("reviewed", share(ladder.reviewed)),
                ("strong", share(ladder.strong)),
            ]),
        ),
        (
            "counts",
            Json::Object(vec![
                ("propositions", Json::Count(e.verdicts.len())),
                ("explained", count("explained")),
                ("assumed", count("assumed")),
                ("waiting_on_review", Json::Count(waiting)),
                ("contradicted", count("contradicted")),
                ("unsupported", count("unsupported")),
            ]),
        ),
        ("statements", Json::List(says.iter().map(|(at, says)| Json::Object(vec![("at", text(at)), ("says", text(says))])).collect())),
        ("propositions", Json::List(propositions.collect())),
        ("model_statements", Json::List(statements.collect())),
        ("errors", Json::List(errors.iter().map(error).collect())),
        ("findings", Json::List(e.findings.iter().map(finding).chain(found.iter().map(read)).collect())),
        ("hints", Json::List(e.hints.iter().map(|h| Json::Object(vec![("code", text(h.code)), ("at", text(&h.at)), ("message", text(&h.message))])).collect())),
        ("reviews_asked", Json::List(e.asks.iter().map(ask).collect())),
        ("tests_asked", Json::List(e.model.asks.iter().map(ask).collect())),
    ])
}
