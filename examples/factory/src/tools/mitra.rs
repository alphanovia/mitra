//! Mitra itself (see mitra.mitra), through the `mitra` program.

use crate::tools::git::write;
use crate::tools::run::{run, scratch, tail};
use crate::vocabulary::{Diagnostics, Folder, Model, Root, Tally};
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
    /// The model in the work folder against the code there and the test
    /// run `report` holds. A model Mitra cannot explain at all (an agent
    /// broke it) counts as one promise without support, and says why.
    pub fn explain(&self, f: &Folder, m: &Model, build: &Root, model_root: &Root, report: &Path) -> Explained {
        let mut args: Vec<String> = vec!["explain".into(), m.entry.clone(), "--code".into(), code_dir(f, build)];
        args.extend(["--report".into(), report.to_string_lossy().into_owned()]);
        let store = f.0.join(&model_root.0).join("evidence.mitra");
        if store.exists() {
            args.extend(["--store".into(), store.to_string_lossy().into_owned()]);
        }
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let r = run(&f.0, &self.program, &refs);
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

    // mitra: implements Mitra::blame
    /// What is not explained (from `explain`), and the weakest links.
    pub fn blame(&self, f: &Folder, m: &Model, build: &Root, report: &Path, not_explained: &Diagnostics) -> Diagnostics {
        let code = code_dir(f, build);
        let r = run(&f.0, &self.program, &["blame", &m.entry, "--code", &code, "--report", &report.to_string_lossy()]);
        Diagnostics(format!("{}\n{}", not_explained.0, tail(&r.out, 40)).trim().to_string())
    }

    /// The tally over the model's ensures, as the model counts it: the
    /// verdict lines whose statement is a part's ensure (`Part::name`, the
    /// part's name capitalised), not a claim (`Part::f::claim`), a link, a
    /// tie or a point. `explain`'s own summary counts all of these: a
    /// claim over integers, or a tie, stays unsupported however many rows
    /// support it, so its summary could never say "all explained".
    pub fn ensures(out: &str) -> Tally {
        let mut t = Tally::default();
        for l in out.lines() {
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

/// The Rust files Mitra reads for ties: the build's `src` folder.
fn code_dir(f: &Folder, build: &Root) -> String {
    let p: PathBuf = f.0.join(&build.0);
    let src = p.join("src");
    (if src.exists() { src } else { p }).to_string_lossy().into_owned()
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
    }
}
