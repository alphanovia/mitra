//! Mitra itself (see mitra.mitra), through the `mitra` program.

use crate::tools::git::write;
use crate::tools::run::{run, scratch, tail};
use crate::vocabulary::{Diagnostics, Folder, Model, Promise, Root, Tally};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Where the `mitra` program is (a setting).
#[derive(Clone, Debug)]
pub struct Mitra {
    pub program: String,
}

/// What `explain` says: the tally, and its lines that are not explained.
pub struct Explained {
    pub tally: Tally,
    pub why: Diagnostics,
}

impl Mitra {
    // mitra: implements Mitra::check
    /// The model alone. Written to a folder of its own first: a given
    /// model need not be in any repository yet.
    pub fn check(&self, m: &Model) -> Result<(), Diagnostics> {
        let dir = scratch("check");
        let _ = std::fs::remove_dir_all(&dir);
        write(&dir, &m.files).map_err(|e| Diagnostics(format!("the model could not be written to be checked: {e}")))?;
        let r = run(&dir, &self.program, &["check", &m.entry]);
        let _ = std::fs::remove_dir_all(&dir);
        if r.ok {
            Ok(())
        } else {
            Err(Diagnostics(format!("{}{}", r.out, r.err)))
        }
    }

    // mitra: implements Mitra::explain
    /// The model `m` (its own files, not the work folder's: the requested
    /// model stays what is judged, whatever an agent did to the folder's)
    /// against the code in the work folder and the test run `report`
    /// holds. Its evidence store is the one among its files. A model Mitra
    /// cannot explain at all counts as one promise without support.
    pub fn explain(&self, f: &Folder, m: &Model, build: &Root, model_root: &Root, report: &Path) -> Explained {
        let dir = scratch("explain");
        if let Err(e) = write(&dir, &m.files) {
            return Explained {
                tally: Tally { explained: 0, assumed: 0, contradicted: 0, unsupported: 1 },
                why: Diagnostics(format!("the model could not be written to be explained: {e}")),
            };
        }
        let mut args: Vec<String> = vec!["explain".into(), m.entry.clone()];
        args.extend(code_args(f, build));
        args.extend(["--report".into(), report.to_string_lossy().into_owned()]);
        let store = dir.join(&model_root.0).join("evidence.mitra");
        if store.exists() {
            args.extend(["--store".into(), store.to_string_lossy().into_owned()]);
        }
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let r = run(&dir, &self.program, &refs);
        let _ = std::fs::remove_dir_all(&dir);
        match Mitra::read(&r.out) {
            Some(_) => {
                let lines: Vec<&str> = r.out.lines().filter(|l| ["unsupported", "contradicted", "assumed"].iter().any(|w| l.starts_with(w))).collect();
                Explained { tally: Mitra::ensures(&r.out), why: Diagnostics(lines.join("\n")) }
            }
            None => Explained {
                tally: Tally { explained: 0, assumed: 0, contradicted: 0, unsupported: 1 },
                why: Diagnostics(format!("mitra explain gave no verdict: {}", tail(&format!("{}{}", r.out, r.err), 30))),
            },
        }
    }

    // mitra: implements Mitra::lost
    /// The promises of `old` (each claim, ensure and require, whitespace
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

    // mitra: implements Mitra::blame
    /// What is not explained (from `explain`), and the weakest links of
    /// the model `m`, staged as `explain` does.
    pub fn blame(&self, f: &Folder, m: &Model, build: &Root, report: &Path, not_explained: &Diagnostics) -> Diagnostics {
        let dir = scratch("blame");
        let weakest = match write(&dir, &m.files) {
            Ok(()) => {
                let mut args: Vec<String> = vec!["blame".into(), m.entry.clone()];
                args.extend(code_args(f, build));
                args.extend(["--report".into(), report.to_string_lossy().into_owned()]);
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                tail(&run(&dir, &self.program, &refs).out, 40)
            }
            Err(e) => format!("the model could not be written for blame: {e}"),
        };
        let _ = std::fs::remove_dir_all(&dir);
        Diagnostics(format!("{}\n{}", not_explained.0, weakest).trim().to_string())
    }

    /// The tally over the model's ensures, as the model counts it: the
    /// verdict lines whose statement is a part's ensure (`Part::name`, the
    /// part's name capitalised), not a claim (`Part::f::claim`), a link, a
    /// tie or a point. `explain`'s own summary counts all of these: a
    /// claim over integers, or a tie, stays unsupported however many rows
    /// support it, so its summary could never say "all explained".
    ///
    /// Contradictions are counted wherever they are: a claim, the code, a
    /// row, a link. An ensure held up by a passing test tied to it stays
    /// assumed even when the claim it rests on is contradicted (a test
    /// that prints rows and asserts nothing): counting ensures alone, the
    /// factory would take wrong code for done.
    pub fn ensures(out: &str) -> Tally {
        let mut t = Tally::default();
        for l in out.lines() {
            if l.starts_with("contradicted ") {
                t.contradicted += 1;
                continue;
            }
            let mut words = l.split_whitespace();
            let (Some(verdict), Some(name), Some(next)) = (words.next(), words.next(), words.next()) else { continue };
            if next.parse::<f64>().is_err() || name.contains(['{', '(']) {
                continue;
            }
            let segs: Vec<&str> = name.split("::").collect();
            let ensure = segs.len() >= 2 && segs[segs.len() - 2].starts_with(|c: char| c.is_ascii_uppercase());
            if !ensure {
                continue;
            }
            match verdict {
                "explained" => t.explained += 1,
                "assumed" => t.assumed += 1,
                "contradicted" => t.contradicted += 1,
                "unsupported" => t.unsupported += 1,
                _ => {}
            }
        }
        t
    }

    /// The tally of `explain`'s last line: `explain: N propositions, E
    /// explained, A assumed (...), C contradicted, U unsupported; ...`.
    pub fn read(out: &str) -> Option<Tally> {
        let line = out.lines().rev().find(|l| l.starts_with("explain:"))?;
        let head = line.split(';').next()?;
        let n = |word: &str| -> Option<i64> {
            head.split(',').find(|p| p.split_whitespace().nth(1) == Some(word))?.split_whitespace().next()?.parse().ok()
        };
        Some(Tally { explained: n("explained")?, assumed: n("assumed")?, contradicted: n("contradicted")?, unsupported: n("unsupported")? })
    }
}

/// Every claim, ensure and require of a model, as written from its
/// keyword to its `;`, comments out and whitespace made single, counted.
pub fn promises(m: &Model) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for (p, bytes) in &m.files {
        if !p.ends_with(".mitra") {
            continue;
        }
        for s in statements(&String::from_utf8_lossy(bytes)) {
            *out.entry(s).or_insert(0) += 1;
        }
    }
    out
}

/// The statements of one file that start with a promise's keyword.
fn statements(text: &str) -> Vec<String> {
    // The text with comments out, and where strings are.
    let mut code = String::new();
    let mut in_string = vec![];
    let mut chars = text.chars().peekable();
    let mut string = false;
    while let Some(c) = chars.next() {
        if !string && c == '/' && chars.peek() == Some(&'/') {
            for c in chars.by_ref() {
                if c == '\n' {
                    code.push('\n');
                    in_string.push(false);
                    break;
                }
            }
            continue;
        }
        if c == '"' {
            string = !string;
        } else if string && c == '\\' {
            code.push(c);
            in_string.push(true);
            if let Some(n) = chars.next() {
                code.push(n);
                in_string.push(true);
            }
            continue;
        }
        code.push(c);
        in_string.push(string || c == '"');
    }
    let cs: Vec<char> = code.chars().collect();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = vec![];
    let mut i = 0;
    while i < cs.len() {
        let starts = !in_string[i] && (i == 0 || !word(cs[i - 1]));
        let kw = ["claim", "ensure", "require"].iter().find(|k| {
            let k: Vec<char> = k.chars().collect();
            starts && cs[i..].starts_with(&k) && cs.get(i + k.len()).is_some_and(|c| c.is_whitespace())
        });
        if kw.is_some() {
            let mut j = i;
            while j < cs.len() && !(cs[j] == ';' && !in_string[j]) {
                j += 1;
            }
            let s: String = cs[i..j.min(cs.len())].iter().collect();
            out.push(s.split_whitespace().collect::<Vec<_>>().join(" "));
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// The Rust files Mitra reads for ties: the build's `src` and `tests`
/// folders (a test's tie may be in either), or the build's root when it
/// has neither. As `--code` arguments, with absolute paths.
fn code_args(f: &Folder, build: &Root) -> Vec<String> {
    let p: PathBuf = f.0.join(&build.0);
    let p = std::fs::canonicalize(&p).unwrap_or(p);
    let mut dirs: Vec<PathBuf> = ["src", "tests"].iter().map(|d| p.join(d)).filter(|d| d.exists()).collect();
    if dirs.is_empty() {
        dirs.push(p);
    }
    dirs.into_iter().flat_map(|d| ["--code".to_string(), d.to_string_lossy().into_owned()]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // mitra: supports Mitra::explains
    #[test]
    fn the_tally_is_read_from_explains_last_line() {
        let out = "explained x\nexplain: 8 propositions, 1 explained, 2 assumed (1 waiting on a review), 3 contradicted, 2 unsupported; 0 findings\n";
        assert_eq!(Mitra::read(out), Some(Tally { explained: 1, assumed: 2, contradicted: 3, unsupported: 2 }));
        assert_eq!(Mitra::read("nothing"), None);
        let out = "assumed      Gate::ands 0.66 (b 0.31)\nunsupported  Gate::both::only_both 0.50 (b 0)\nassumed      {Gate::both::only_both} Gate::ands {Gate::ands} 0.60 (b 0)\nunsupported  Gate::both at src/lib.rs/both 0.50 (b 0)\nexplained    correct(Gate::both, (true, true)) 0.67 (b 0)\ncontradicted Outer::Inner::kept 0.1 (b 0)\n";
        assert_eq!(Mitra::ensures(out), Tally { explained: 0, assumed: 1, contradicted: 1, unsupported: 0 });
        // An ensure assumed on a test's tie, over a contradicted claim: the contradiction counts.
        let out = "assumed      Gate::ands 0.66 (b 0.31)\ncontradicted Gate::both::only_both 0.41 (b 0)\ncontradicted correct(Gate::both, (true, false)) 0.45 (b 0.24)\n";
        assert_eq!(Mitra::ensures(out), Tally { explained: 0, assumed: 1, contradicted: 2, unsupported: 0 });
    }
}
