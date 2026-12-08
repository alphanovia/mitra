//! Mitra (see world.mitra), through the `mitra` program.

use crate::run::{run, scratch, tail, write};
use crate::vocabulary::{Folder, Log, Model, Promise, Tally, Tests, Tree};
use std::collections::BTreeMap;

/// The model's store: where reviews are written, at the model's root.
pub const STORE: &str = "evidence.mitra";

/// Mitra, through the `mitra` program (a setting).
#[derive(Clone, Debug)]
pub struct MitraCli {
    pub program: String,
}

/// The asks Mitra gives for what the built program has not shown: an
/// end-to-end example of the model no measured run gave (X021), a test
/// of an evaluation no test of the system ran (X022), or ran on some of
/// its entries only (X023). Each counts one.
pub const UNMEASURED: [&str; 3] = ["ask[X021", "ask[X022", "ask[X023"];

impl crate::world::Mitra for MitraCli {
    /// The model alone, written to a folder of its own first. A model
    /// that promises nothing (no ensure, require or claim) is refused:
    /// there is nothing to build.
    fn check(&self, m: &Model) -> Result<Model, Log> {
        if promises(m).is_empty() {
            return Err(Log::of("the model promises nothing (no ensure, require or claim): there is nothing to build"));
        }
        let dir = scratch("check");
        if let Err(e) = write(&dir, &m.files) {
            return Err(Log::of(format!("the model could not be written to be checked: {e}")));
        }
        let r = run(&dir, &self.program, &["check", &m.entry]);
        let _ = std::fs::remove_dir_all(&dir);
        if r.ok {
            Ok(m.clone())
        } else {
            Err(Log::of(format!("{}{}", r.out, r.err)))
        }
    }

    /// The model in the work folder, against the code there (the build's
    /// `src` and `tests`, and each workspace member's), the test run `r`
    /// and the store. `explain` gives the verdicts, and the model
    /// column's contradictions are added to the system's; `asks` gives
    /// every ask, which explain cuts short. A model Mitra cannot read
    /// explains nothing: one promise unsupported, and why.
    fn explain(&self, f: &Folder, m: &Model, _t: &Tree, r: &Tests) -> Tally {
        let report = scratch("report");
        if let Err(e) = std::fs::write(&report, &r.output) {
            return unread(format!("cannot write the test report: {e}"));
        }
        let mut args: Vec<String> = vec![m.entry.clone()];
        let build = f.path.join(&f.build_root);
        let build = std::fs::canonicalize(&build).unwrap_or(build);
        for d in ["src", "tests"] {
            if build.join(d).exists() {
                args.extend(["--code".into(), build.join(d).to_string_lossy().into_owned()]);
            }
        }
        args.extend(["--report".into(), report.to_string_lossy().into_owned()]);
        if m.files.contains_key(STORE) {
            args.extend(["--store".into(), STORE.into()]);
        }
        let ran = |command: &str| {
            let all: Vec<&str> = std::iter::once(command).chain(args.iter().map(String::as_str)).collect();
            run(&f.path.join(&f.model_root), &self.program, &all)
        };
        let (out, asks) = (ran("explain"), ran("asks"));
        let _ = std::fs::remove_file(&report);
        match read(&out.out) {
            Some(t) => {
                // What explain found, then every ask (`mitra asks`).
                let found = out.out.lines().filter(|l| ["contradicted", "finding[", "error["].iter().any(|w| l.starts_with(w)));
                let said: Vec<String> = found.chain(asks.out.lines().filter(|l| !l.trim().is_empty())).map(String::from).collect();
                let unmeasured = asks.out.lines().filter(|l| UNMEASURED.iter().any(|u| l.starts_with(u))).count() as i64;
                Tally { contradicted: t.contradicted + model_contradicted(&out.out), unmeasured, said: Log(said), ..t }
            }
            None => unread(format!("mitra explain gave no verdict: {}", tail(&format!("{}{}", out.out, out.err), 30))),
        }
    }
}

/// The promises of `old` (each claim, ensure, require and rule, and
/// each test of an evaluation with its body; whitespace and comments
/// aside) that `new` no longer states, or states fewer times.
pub fn lost(old: &Model, new: &Model) -> Vec<Promise> {
    let have = promises(new);
    let mut gone = vec![];
    for (p, n) in promises(old) {
        for _ in have.get(&p).copied().unwrap_or(0)..n {
            gone.push(Promise(p.clone()));
        }
    }
    gone
}

/// What the model column says is contradicted: `model: N statements,
/// …, C contradicted, …` (none if explain gives no model column).
pub fn model_contradicted(out: &str) -> i64 {
    let Some(line) = out.lines().rev().find(|l| l.starts_with("model:")) else { return 0 };
    line.split([',', ';']).find_map(|p| p.trim().strip_suffix(" contradicted")?.trim().parse().ok()).unwrap_or(0)
}

fn unread(why: String) -> Tally {
    Tally { unsupported: 1, said: Log::of(why), ..Tally::default() }
}

/// The tally of `explain`'s last line: `explain: N propositions, E
/// explained, A assumed (...), C contradicted, U unsupported; ...`.
pub fn read(out: &str) -> Option<Tally> {
    let line = out.lines().rev().find(|l| l.starts_with("explain:"))?;
    let head = line.split(';').next()?;
    let n = |word: &str| -> Option<i64> { head.split(',').find(|p| p.split_whitespace().nth(1) == Some(word))?.split_whitespace().next()?.parse().ok() };
    Some(Tally { explained: n("explained")?, assumed: n("assumed")?, contradicted: n("contradicted")?, unsupported: n("unsupported")?, ..Tally::default() })
}

/// Every claim, ensure and require of a model, as written from its keyword
/// to its `;`, comments out and whitespace made single, counted.
pub fn promises(m: &Model) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for (p, bytes) in &m.files {
        if p.ends_with(".mitra") {
            for s in statements(&String::from_utf8_lossy(bytes)) {
                *out.entry(s).or_insert(0) += 1;
            }
        }
    }
    out
}

/// The statements of one file that start with a promise's keyword.
/// A word `rule` or `test` that is a name elsewhere (`fn test(…)`) is
/// followed by `(`, not a space, and is not read as one.
fn statements(text: &str) -> Vec<String> {
    // The text with comments out, and which characters are in a string.
    let (mut code, mut quoted) = (vec![], vec![]);
    let mut chars = text.chars().peekable();
    let mut string = false;
    while let Some(c) = chars.next() {
        if !string && c == '/' && chars.peek() == Some(&'/') {
            for c in chars.by_ref() {
                if c == '\n' {
                    break;
                }
            }
            code.push('\n');
            quoted.push(false);
            continue;
        }
        if string && c == '\\' {
            code.push(c);
            quoted.push(true);
            if let Some(n) = chars.next() {
                code.push(n);
                quoted.push(true);
            }
            continue;
        }
        if c == '"' {
            string = !string;
        }
        code.push(c);
        quoted.push(string || c == '"');
    }
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = vec![];
    let mut i = 0;
    while i < code.len() {
        let starts = !quoted[i] && (i == 0 || !word(code[i - 1]));
        let kw = ["claim", "ensure", "require", "rule", "test"].into_iter().find(|k| {
            let k: Vec<char> = k.chars().collect();
            starts && code[i..].starts_with(&k) && code.get(i + k.len()).is_some_and(|c| c.is_whitespace())
        });
        if let Some(kw) = kw {
            let mut j = i;
            if kw == "test" {
                // A test of an evaluation: its head and its whole body,
                // up to the brace that closes it.
                let mut depth = 0;
                while j < code.len() {
                    if !quoted[j] && code[j] == '{' {
                        depth += 1;
                    } else if !quoted[j] && code[j] == '}' {
                        depth -= 1;
                        if depth == 0 {
                            j += 1;
                            break;
                        }
                    }
                    j += 1;
                }
            } else {
                while j < code.len() && !(code[j] == ';' && !quoted[j]) {
                    j += 1;
                }
            }
            let s: String = code[i..j].iter().collect();
            out.push(s.split_whitespace().collect::<Vec<_>>().join(" "));
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Mitra;

    #[test]
    fn the_model_columns_contradictions_are_read() {
        let out = "model: 20 statements, 1 proved, 11 true on the paths read, 2 contradicted, 0 reviewed, 8 unknown; 0 lent\nexplain: 3 propositions";
        assert_eq!(model_contradicted(out), 2);
        assert_eq!(model_contradicted("explain: 3 propositions"), 0);
    }

    // mitra: supports Mitra::judges
    #[test]
    fn the_tally_is_read_from_explains_last_line() {
        let out = "explained x\nexplain: 8 propositions, 1 explained, 2 assumed (1 waiting on a review), 3 contradicted, 2 unsupported; 0 findings\n";
        let t = read(out).unwrap();
        assert_eq!((t.explained, t.assumed, t.contradicted, t.unsupported), (1, 2, 3, 2));
        assert!(read("nothing").is_none());
    }

    // mitra: supports Mitra::judges
    #[test]
    fn a_model_that_promises_nothing_is_refused() {
        let m = |text: &str| Model { files: [("m.mitra".to_string(), text.as_bytes().to_vec())].into(), entry: "m.mitra".into() };
        // Refused before `mitra` runs: the program need not exist.
        let mitra = MitraCli { program: "no-such-mitra".into() };
        for text in ["", "// a tool that counts words\n// in TypeScript\n", "subject A { fn f(x: integer) -> y: integer { x } }"] {
            assert!(mitra.check(&m(text)).unwrap_err().text().contains("promises nothing"), "{text:?}");
        }
        assert!(lost(&m(""), &m("")).is_empty());
    }

    // mitra: supports Mitra::compares
    #[test]
    fn a_reworded_or_dropped_promise_is_lost() {
        let m = |text: &str| Model { files: [("m.mitra".to_string(), text.as_bytes().to_vec())].into(), entry: "m.mitra".into() };
        let old = m("subject A {\n  // a comment; with a semicolon\n  ensure up: \"goes up\";\n  fn f(x: integer) -> y: integer { x } where { claim same: y == x; }\n}\n");
        let new = m("subject A {\n  ensure up:   \"goes up\";\n  fn f(x: integer) -> y: integer { x } where { claim same: y >= x; }\n}\n");
        assert_eq!(lost(&old, &new), vec![Promise("claim same: y == x".into())]);
        assert!(lost(&old, &old).is_empty());
    }
}
