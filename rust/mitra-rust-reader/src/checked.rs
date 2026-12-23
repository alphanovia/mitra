//! What a checker printed about the item a store tie joins to a file
//! that is no Rust (gap 35, the user's route 1, 2026-12-19): Mitra never
//! reads the file, a command that knows its kind does, and prints what it
//! saw in the rows tests print.
//!
//! ```text
//! mitra: row Deploy::webapp::port () -> 8080
//! mitra: holds Deploy::webapp::published
//! mitra: fails Deploy::webapp::published no port is published
//! mitra: missing no key `services/webapp`
//! ```
//!
//! A row measures a function of the tied item, a verdict is of
//! one of its ensures, `missing` says the place inside the
//! file is not there (R015). Each by the voice `checker:<name>`.

use mitra_lang::catalogue::{R001, R007, R008, R015, R017};
use mitra_lang::evidence::{Ledger, Measurement, Ruling};
use mitra_lang::model::{Model, Path, Tie};
use mitra_lang::store::{finding, read_printed, ReaderFinding};

/// What one run of a checker on one tie gave.
#[derive(Debug, Default)]
pub struct Checked {
    pub measurements: Vec<Measurement>,
    pub rulings: Vec<Ruling>,
    /// Each ensure that failed, and the checker's reason.
    pub reasons: Vec<(Path, String)>,
    pub findings: Vec<ReaderFinding>,
    /// Each function measured, tied where its item is: the checker
    /// read it there.
    pub ties: Vec<Tie>,
}

/// `output`, what the checker `name` printed on `tie`; `store` and
/// `line` are where the tie is written, which a finding points at.
pub fn checked(
    model: &Model,
    name: &str,
    tie: &Tie,
    output: &str,
    store: &str,
    line: usize,
) -> Checked {
    let mut c = Checked::default();
    let voice = format!("checker:{name}");
    let place = tie.at.path.join("/");
    let item = tie.item.to_string();
    let under = |p: &Path| {
        let p = p.to_string();
        p == item || p.starts_with(&format!("{item}::"))
    };
    let mut said = false;
    for text in output.lines() {
        let text = text.trim();
        let Some(rest) = text.strip_prefix("mitra: ") else {
            continue;
        };
        let (word, rest) = rest.split_once(' ').unwrap_or((rest, ""));
        let rest = rest.trim();
        let unread = |why: &str| {
            let message = format!("the checker `{name}` on `{place}` printed `{text}`, {why}");
            finding(R001, store, line, message)
        };
        match word {
            "missing" => {
                said = true;
                let why = match rest.is_empty() {
                    true => String::new(),
                    false => format!(": {rest}"),
                };
                let message = format!("`{}` is tied to `{place}`, and the checker `{name}` finds nothing there{why}", tie.item);
                c.findings.push(finding(R015, store, line, message));
            }
            "holds" | "fails" => {
                let (at, reason) = rest.split_once(' ').unwrap_or((rest, ""));
                let Some(at) = parse_path(at) else {
                    c.findings.push(unread("which names no ensure: `mitra: holds a::b`"));
                    continue;
                };
                if !under(&at) {
                    let message = format!("the checker `{name}` on `{place}` judged `{at}`, which is not `{}` nor in it: a checker speaks of its tie's item only", tie.item);
                    c.findings.push(finding(R007, store, line, message));
                    continue;
                }
                said = true;
                if word == "fails" {
                    c.reasons.push((at.clone(), reason.trim().to_string()));
                }
                c.rulings.push(Ruling { prop: at, by: voice.clone(), passed: word == "holds" });
            }
            "row" => {
                let Some((at, values)) = rest.split_once(' ') else {
                    c.findings.push(unread("which is no row: `mitra: row a::f (inputs) -> output`"));
                    continue;
                };
                let Some(path) = parse_path(at) else {
                    c.findings.push(unread("which names no function"));
                    continue;
                };
                if !under(&path) {
                    let message = format!("the checker `{name}` on `{place}` measured `{path}`, which is not `{}` nor in it: a checker speaks of its tie's item only", tie.item);
                    c.findings.push(finding(R007, store, line, message));
                    continue;
                }
                let source = format!("measure {path} {values} by \"{voice}\";");
                let through = Tie { item: path.clone(), at: tie.at.clone() };
                if !c.ties.contains(&through) {
                    c.ties.push(through);
                }
                match read_printed(store, &source, model, &c.ties) {
                    Ok((ledger, more)) => {
                        said = true;
                        c.measurements.extend(ledger.measurements);
                        c.findings.extend(more.into_iter().map(|f| ReaderFinding { line, ..f }));
                    }
                    Err(e) => c.findings.push(unread(&format!("which is no row of Mitra values: {}", e.message))),
                }
            }
            _ => c.findings.push(unread("and a checker's line is `mitra: row`, `holds`, `fails` or `missing`")),
        }
    }
    if !said && c.findings.is_empty() {
        let message = format!("the checker `{name}` on `{place}` said nothing of `{}`: no row, verdict or `missing`", tie.item);
        c.findings.push(finding(R017, store, line, message));
    }
    c
}

/// Drops each review that sees a checker which, in this run, did not say
/// the promise holds: it counts only while the checker does, as one that
/// sees a test counts only while the test passes (R008). `store` and
/// `text` are the store the reviews are written in.
pub fn unseen(ledger: &mut Ledger, store: &str, text: &str) -> Vec<ReaderFinding> {
    let rulings = &ledger.rulings;
    let mut findings = vec![];
    ledger.reviews.retain(|r| {
        let mut sees = r.seeing.iter().filter(|v| v.starts_with("checker:"));
        let Some(gone) = sees.find(|v| !rulings.iter().any(|s| s.prop == r.prop && &s.by == *v && s.passed)) else { return true };
        let why = match rulings.iter().any(|s| s.prop == r.prop && s.by == *gone) {
            true => "says it fails",
            false => "said nothing of it in this run",
        };
        let (prop, by) = (r.prop.to_string(), &r.by);
        let line = text.lines().position(|l| l.contains(&prop) && l.contains(gone.as_str()) && l.contains(by.as_str())).map_or(1, |k| k + 1);
        let message = format!("the checker `{}` {why}: the review of `{prop}` by `{by}` counts only while it says that it holds", gone.trim_start_matches("checker:"));
        findings.push(finding(R008, store, line, message));
        false
    });
    findings
}

/// `a::b::c` as a path: the part `a::b`, then its item `c`.
fn parse_path(text: &str) -> Option<Path> {
    let names: Vec<&str> = text.split("::").collect();
    let fits = |n: &&str| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '_');
    if !names.iter().all(fits) {
        return None;
    }
    Some(match text.rsplit_once("::") {
        Some((part, name)) => Path::to(&[part, name]),
        None => Path::to(&[text]),
    })
}
