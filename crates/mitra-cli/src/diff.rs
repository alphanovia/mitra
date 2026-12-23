//! `mitra diff BEFORE AFTER`: what two runs of `mitra explain … --json`
//! say apart (ouivibe's 12, the user's D of 2026-12-23): each piece of
//! the model added, altered or removed, what it says, and each verdict
//! on the system that moved. It reads the two files alone: no model, no
//! code and no version control.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

/// What one run said: each piece's text, and each proposition's verdict,
/// a promise's with its strength.
struct Said {
    says: BTreeMap<String, String>,
    verdicts: BTreeMap<String, String>,
}

impl Said {
    fn read(file: &Path) -> Result<Said, String> {
        let shown = file.display();
        let text = std::fs::read_to_string(file).map_err(|e| format!("cannot read {shown}: {e}"))?;
        let json: Value = serde_json::from_str(&text).map_err(|e| format!("{shown} is no JSON: {e}"))?;
        let list = |key: &str| json.get(key).and_then(Value::as_array);
        let (Some("explain"), Some(statements), Some(propositions)) = (json["command"].as_str(), list("statements"), list("propositions")) else {
            return Err(format!("{shown} is not what this version's `mitra explain … --json {shown}` writes"));
        };
        let word = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_string();
        let verdict = |p: &Value| match p["strength"].as_str() {
            Some(strength) => format!("{}, {strength}", word(p, "verdict")),
            None => word(p, "verdict"),
        };
        Ok(Said {
            says: statements.iter().map(|s| (word(s, "at"), word(s, "says"))).collect(),
            verdicts: propositions.iter().map(|p| (word(p, "says"), verdict(p))).collect(),
        })
    }
}

/// The differences, a block for each piece, then the count.
fn told(before: &Said, after: &Said) -> String {
    let mut out = String::new();
    let (mut added, mut altered, mut removed, mut moved) = (0, 0, 0, 0);
    let all: BTreeSet<&String> = [before, after].iter().flat_map(|s| s.says.keys().chain(s.verdicts.keys())).collect();
    for at in all {
        let (was, now) = (before.says.get(at), after.says.get(at));
        let (had, has) = (before.verdicts.get(at), after.verdicts.get(at));
        let known = |s: &Said| s.says.contains_key(at) || s.verdicts.contains_key(at);
        let how = match (known(before), known(after)) {
            (false, _) => {
                added += 1;
                "added"
            }
            (_, false) => {
                removed += 1;
                "removed"
            }
            _ if was != now => {
                altered += 1;
                "altered"
            }
            _ if had != has => "same",
            _ => continue,
        };
        out += &format!("{how:<8} {at}\n");
        let indented = |t: &String| t.replace('\n', "\n         ");
        if was != now {
            for (label, text) in [("was", was), ("now", now)] {
                if let Some(text) = text {
                    out += &format!("    {label}: {}\n", indented(text));
                }
            }
        }
        match (had, has) {
            (Some(a), Some(b)) if a != b => {
                moved += 1;
                out += &format!("    system: {a} -> {b}\n");
            }
            (_, Some(b)) => out += &format!("    system: {b}\n"),
            (Some(a), None) => out += &format!("    system: was {a}\n"),
            (None, None) => {}
        }
    }
    let line = format!("diff: {added} added, {altered} altered, {removed} removed; {moved} verdicts moved\n");
    if out.is_empty() {
        line
    } else {
        format!("{out}\n{line}")
    }
}

/// Runs the command: 0 whatever differs, 2 when a file does not read.
pub fn run(args: &[String]) -> ExitCode {
    let [before, after] = args else {
        eprintln!("usage: mitra diff BEFORE AFTER, each a file `mitra explain … --json FILE` wrote");
        return ExitCode::from(2);
    };
    match (Said::read(Path::new(before)), Said::read(Path::new(after))) {
        (Ok(before), Ok(after)) => {
            // A closed pipe is no fault (`mitra diff … | head`).
            let _ = std::io::stdout().write_all(told(&before, &after).as_bytes());
            ExitCode::SUCCESS
        }
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}
