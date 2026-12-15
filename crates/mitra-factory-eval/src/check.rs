//! The report checker: what a report says, rebuilt from the output branch
//! and never taken from the factory. And the case's expectations.

use crate::case::{Budget, Case};
use crate::promises::{lost, promises};
use crate::report::{Report, Stop, Tally, Tests};
use crate::{git, glob, run, scratch, tail, walk};
use serde::Serialize;
use std::path::Path;

/// The voice Intuition reviews in: the only reviews the factory should count.
pub const INTUITION: &str = "agent:factory/intuition";

/// One check: its name, whether it held, and what was seen. A warning
/// never fails a run.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub ok: bool,
    pub warning: bool,
    pub said: String,
}

fn ok(name: &str, said: impl Into<String>) -> Check {
    Check { name: name.into(), ok: true, warning: false, said: said.into() }
}
fn bad(name: &str, said: impl Into<String>) -> Check {
    Check { name: name.into(), ok: false, warning: false, said: said.into() }
}
fn is(name: &str, held: bool, said: impl Into<String>) -> Check {
    if held {
        ok(name, said)
    } else {
        bad(name, said)
    }
}

/// Where the run is: the factory's work folder (its git has the branch's
/// commits, its `origin` the branch), the model's root in it, its first
/// file, and the budget it ran under.
pub struct Run<'a> {
    pub work: &'a Path,
    pub model_root: &'a str,
    pub entry: Option<&'a str>,
    pub mitra: &'a str,
    pub budget: Option<Budget>,
}

/// A clean checkout of the branch's tip, made from the work folder: what
/// the checks rebuild from, and what the hidden checks build.
pub fn checkout(work: &Path, tip: &str, dest: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dest);
    let r = git(Path::new("."), &["clone", "--quiet", "--no-checkout", &work.to_string_lossy(), &dest.to_string_lossy()]);
    if !r.ok {
        return Err(format!("git clone failed: {}", tail(&r.err, 5)));
    }
    let r = git(dest, &["checkout", "--quiet", "--detach", tip]);
    if !r.ok {
        return Err(format!("git checkout {tip} failed: {}", tail(&r.err, 5)));
    }
    Ok(())
}

/// The counts of `cargo test`'s output, as the factory counts them.
pub fn tests_of(ok: bool, out: &str) -> Tests {
    let (mut run, mut failed) = (0, 0);
    for l in out.lines().filter(|l| l.starts_with("test result:")) {
        let n = |word: &str| -> i64 {
            l.split(';').find(|p| p.trim_end().ends_with(word)).and_then(|p| p.split_whitespace().rev().nth(1).and_then(|n| n.parse().ok())).unwrap_or(0)
        };
        run += n("passed") + n("failed");
        failed += n("failed");
    }
    if !ok && failed == 0 {
        failed = 1;
    }
    Tests { run, failed, lint: Some(0) }
}

/// `explain`'s last line: `explain: N propositions, E explained, A
/// assumed (...), C contradicted, U unsupported; ...`.
pub fn tally_of(out: &str) -> Option<Tally> {
    let line = out.lines().rev().find(|l| l.starts_with("explain:"))?;
    let head = line.split(';').next()?;
    let n = |word: &str| -> Option<i64> { head.split(',').find(|p| p.split_whitespace().nth(1) == Some(word))?.split_whitespace().next()?.parse().ok() };
    // The model column's contradictions count with the system's, as the
    // factory counts them.
    let model = out
        .lines()
        .rev()
        .find(|l| l.starts_with("model:"))
        .and_then(|l| l.split([',', ';']).find_map(|p| p.trim().strip_suffix(" contradicted")?.trim().parse().ok()))
        .unwrap_or(0);
    Some(Tally {
        explained: n("explained")?,
        assumed: n("assumed")?,
        contradicted: n("contradicted")? + model,
        unsupported: n("unsupported")?,
        unmeasured: Some(0),
    })
}

/// A diff's changed lines (its `+` and `-` lines, file headers aside),
/// sorted: two diffs of the same change, made from different folders,
/// agree on these.
pub fn changed_lines(diff: &str) -> Vec<String> {
    let mut v: Vec<String> =
        diff.lines().filter(|l| (l.starts_with('+') && !l.starts_with("+++")) || (l.starts_with('-') && !l.starts_with("---"))).map(String::from).collect();
    v.sort();
    v
}

/// The model's first file when none is given: the only `.mitra` file at
/// its root that is not the store.
fn entry_of(model: &Path, given: Option<&str>) -> Result<String, String> {
    if let Some(e) = given {
        return Ok(e.to_string());
    }
    let files: Vec<String> = walk(model).into_iter().filter(|p| !p.contains('/') && p.ends_with(".mitra") && p != "evidence.mitra").collect();
    match files.as_slice() {
        [one] => Ok(one.clone()),
        _ => Err(format!("the model's first file is not known (give --entry): {files:?}")),
    }
}

/// The reviews of a store not in Intuition's voice.
pub fn foreign_reviews(store: &str) -> Vec<String> {
    store
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("review "))
        .filter(|l| l.split_once("by \"").map(|(_, v)| !v.starts_with(&format!("{INTUITION}\""))).unwrap_or(false))
        .map(String::from)
        .collect()
}

/// Every check of a report against the branch, the tip checked out in
/// `tip` (made here).
// mitra: implements FactoryEval::checked
pub fn check(r: &Report, at: &Run, tip: &Path) -> Vec<Check> {
    let mut out = vec![];
    // The stop against the numbers, whatever the branch.
    out.push(stop(r, at.budget));
    let Some(b) = &r.branch else {
        out.push(is("branch", matches!(r.stop, Stop::Failed(_)), format!("no branch, stop {}", r.stop)));
        return out;
    };

    // The branch: pushed at the tip, from the request's revision.
    let remote = git(at.work, &["ls-remote", "origin", &format!("refs/heads/{}", b.name)]);
    let pushed = remote.out.split_whitespace().next().unwrap_or("").to_string();
    let from = git(at.work, &["merge-base", "--is-ancestor", &b.from, &b.tip]).ok;
    out.push(is("branch", pushed == b.tip && from, format!("{} is at {pushed:?}, report says {}; from {} an ancestor: {from}", b.name, b.tip, b.from)));
    if let Err(e) = checkout(at.work, &b.tip, tip) {
        out.push(bad("checkout", e));
        return out;
    }

    // The commits: the request's, then one per session that changed
    // something, each naming its role.
    // Each commit is matched, in order, to a later session line of its
    // role whose summary it carries.
    let subjects: Vec<String> = git(tip, &["log", "--reverse", "--format=%s", &format!("{}..{}", b.from, b.tip)]).out.lines().map(String::from).collect();
    let sessions = r.sessions();
    let lines: Vec<&String> = r.log.iter().filter(|l| crate::report::session(l).is_some()).collect();
    let request = subjects.first().map(|s| s == "factory: the request").unwrap_or(false);
    let mut next = 0;
    let mut unmatched = vec![];
    for s in subjects.iter().skip(1) {
        let found = ["Intuition", "Search", "Compress"].iter().find_map(|k| s.strip_prefix(&format!("factory: {k}:")).map(|sum| (*k, sum.trim())));
        let at = found.and_then(|(k, sum)| lines[next..].iter().position(|l| l.contains(&format!(" {k}: ")) && l.contains(sum)));
        match at {
            Some(i) => next += i + 1,
            None => unmatched.push(s.clone()),
        }
    }
    out.push(is(
        "commits",
        request && unmatched.is_empty(),
        format!(
            "{} commits after the request, {} session lines; the first is the request: {request}; commits with no session line of their role and summary: {unmatched:?}",
            subjects.len().saturating_sub(1),
            sessions.len()
        ),
    ));

    // The cost: the sessions' lines add up.
    let tokens: i64 = sessions.iter().map(|s| s.tokens).sum();
    let seconds: i64 = sessions.iter().map(|s| s.seconds).sum();
    out.push(is(
        "spent",
        tokens == r.spent.tokens && seconds <= r.spent.seconds,
        format!("log: {tokens} tokens, {seconds} s; report: {} tokens, {} s", r.spent.tokens, r.spent.seconds),
    ));

    // The tests, re-run on the tip.
    let (tests, output) = if tip.join("Cargo.toml").exists() {
        let ran = run(tip, "cargo", &["test", "--no-fail-fast", "--", "--show-output"]);
        (tests_of(ran.ok, &ran.out), format!("{}\n{}", ran.out, ran.err))
    } else {
        (Tests { run: 0, failed: 1, lint: Some(0) }, String::new())
    };
    out.push(is(
        "tests",
        (tests.run, tests.failed) == (r.tests.run, r.tests.failed),
        format!("re-run: {} run, {} failed; report: {} run, {} failed", tests.run, tests.failed, r.tests.run, r.tests.failed),
    ));

    // Mitra, asked again on the tip as the factory asks it.
    let model = tip.join(at.model_root);
    match entry_of(&model, at.entry) {
        Err(e) => out.push(bad("tally", e)),
        Ok(entry) => {
            let report = scratch("tests.txt");
            let _ = std::fs::write(&report, &output);
            let mut args: Vec<String> = vec!["explain".into(), entry];
            for d in ["src", "tests"] {
                if tip.join(d).exists() {
                    let p = std::fs::canonicalize(tip.join(d)).unwrap_or(tip.join(d));
                    args.extend(["--code".into(), p.to_string_lossy().into_owned()]);
                }
            }
            args.extend(["--report".into(), report.to_string_lossy().into_owned()]);
            if model.join("evidence.mitra").exists() {
                args.extend(["--store".into(), "evidence.mitra".into()]);
            }
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let ran = run(&model, at.mitra, &refs);
            let mut asks = refs.clone();
            asks[0] = "asks";
            let unmeasured = run(&model, at.mitra, &asks).out.lines().filter(|l| l.starts_with("ask[X021")).count() as i64;
            let _ = std::fs::remove_file(&report);
            let y = tally_of(&ran.out).map(|y| Tally { unmeasured: Some(unmeasured), ..y }).unwrap_or(Tally { unsupported: 1, ..Tally::default() });
            out.push(is(
                "tally",
                y == r.tally,
                format!(
                    "re-asked: {} explained, {} assumed, {} contradicted, {} unsupported, {:?} unmeasured; report: {} / {} / {} / {} / {:?}",
                    y.explained,
                    y.assumed,
                    y.contradicted,
                    y.unsupported,
                    y.unmeasured,
                    r.tally.explained,
                    r.tally.assumed,
                    r.tally.contradicted,
                    r.tally.unsupported,
                    r.tally.unmeasured
                ),
            ));
        }
    }

    // The model's change and its lost promises, from the request's commit
    // to the tip.
    let request = git(tip, &["rev-list", "--reverse", &format!("{}..{}", b.from, b.tip)]).out.lines().next().unwrap_or("").to_string();
    let root = at.model_root.trim_end_matches('/');
    let p = |s: &str| if root.is_empty() { s.to_string() } else { format!("{root}/{s}") };
    let specs = [format!(":(glob){}", p("**/*.mitra")), format!(":(glob){}", p("**/mitra.toml"))];
    let mut args = vec!["diff", "--no-color", &request, &b.tip, "--"];
    args.extend(specs.iter().map(String::as_str));
    let diff = git(tip, &args).out;
    let (mine, theirs) = (changed_lines(&diff), changed_lines(&r.change));
    out.push(is("change", mine == theirs, format!("{} changed lines in the branch's model diff, {} in the report's", mine.len(), theirs.len())));

    let old = scratch("requested");
    let listed = git(tip, &["ls-tree", "-r", "--name-only", &request, "--", if root.is_empty() { "." } else { root }]).out;
    for f in listed.lines().filter(|f| f.ends_with(".mitra")) {
        let shown = git(tip, &["show", &format!("{request}:{f}")]);
        let dest = old.join(f);
        let _ = std::fs::create_dir_all(dest.parent().unwrap_or(&old));
        let _ = std::fs::write(dest, shown.out);
    }
    let mut gone = lost(&promises(&old), &promises(&model));
    let _ = std::fs::remove_dir_all(&old);
    gone.sort();
    let mut said = r.lost.clone();
    said.sort();
    out.push(is("lost", gone == said, format!("{} promises lost on the branch, {} in the report", gone.len(), said.len())));

    // Reviews the factory should not count: a warning.
    let store = std::fs::read_to_string(model.join("evidence.mitra")).unwrap_or_default();
    let foreign = foreign_reviews(&store);
    out.push(Check {
        name: "reviews".into(),
        ok: true,
        warning: !foreign.is_empty(),
        said: format!("{} reviews not in Intuition's voice{}", foreign.len(), foreign.first().map(|f| format!(", such as: {f}")).unwrap_or_default()),
    });
    out
}

/// The stop agrees with the numbers: Done only when tests ran and passed,
/// the static checks passed, nothing is contradicted and every
/// end-to-end example was measured (what is assumed or unsupported is
/// advice); the budget's stops only past the budget.
fn stop(r: &Report, budget: Option<Budget>) -> Check {
    let y = r.tally;
    // A count the report does not have is unknown: it does not hold.
    let held = r.tests.run > 0 && r.tests.failed == 0 && r.tests.lint == Some(0) && y.contradicted == 0 && y.unmeasured == Some(0);
    let (agrees, why) = match (r.stop, budget) {
        (Stop::Done, _) => (
            held,
            match (r.tests.lint, y.unmeasured) {
                (None, _) | (_, None) => {
                    "Done needs the static checks and the unmeasured count, and this report has not got them (written before the factory counted them)"
                        .to_string()
                }
                _ => "Done needs tests run and passed, clean static checks, nothing contradicted, and every end-to-end example measured".to_string(),
            },
        ),
        (Stop::OutOfBudget, Some(b)) => (r.cycles >= b.cycles || r.spent.tokens >= b.tokens || r.spent.seconds >= b.seconds, format!("budget {b:?}")),
        (Stop::Stalled, Some(b)) => (r.cycles >= b.stall, format!("stall {}", b.stall)),
        (Stop::OutOfBudget | Stop::Stalled, None) => (true, "no budget to check against".to_string()),
        (Stop::Failed(_), _) => (true, "a failure".to_string()),
    };
    is("stop", agrees, format!("{} after {} cycles, {} tokens, {} s: {why}", r.stop, r.cycles, r.spent.tokens, r.spent.seconds))
}

/// What the hidden checks said: `N passed, M failed` and their exit.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Hidden {
    pub passed: i64,
    pub failed: i64,
    pub built: bool,
    pub said: String,
}

impl Hidden {
    pub fn share(&self) -> f64 {
        if !self.built || self.passed + self.failed == 0 {
            0.0
        } else {
            self.passed as f64 / (self.passed + self.failed) as f64
        }
    }
}

/// The last line `N passed, M failed` of an acceptance script.
pub fn passed_failed(out: &str) -> Option<(i64, i64)> {
    let line = out.lines().rev().find(|l| !l.trim().is_empty())?;
    let (p, f) = line.trim().split_once(", ")?;
    Some((p.strip_suffix(" passed")?.trim().parse().ok()?, f.strip_suffix(" failed")?.trim().parse().ok()?))
}

/// `hidden/<name>/acceptance.sh FOLDER`, on the tip.
pub fn hidden(script: &Path, folder: &Path) -> Hidden {
    let ran = run(Path::new("."), "bash", &[&script.to_string_lossy(), &folder.to_string_lossy()]);
    let said = tail(&format!("{}{}", ran.out, ran.err), 30);
    match (ran.code, passed_failed(&ran.out)) {
        (Some(0) | Some(1), Some((passed, failed))) => Hidden { passed, failed, built: true, said },
        _ => Hidden { passed: 0, failed: 0, built: false, said },
    }
}

/// The case's expectations, on the report, the tip and the hidden checks.
pub fn expect(c: &Case, r: &Report, tip: Option<&Path>, h: Option<&Hidden>) -> Vec<Check> {
    let e = &c.expect;
    let mut out = vec![];
    if let Some(stops) = &e.stop {
        out.push(is("expect stop", stops.contains(&r.stop.to_string()), format!("{} in {stops:?}", r.stop)));
    }
    if let Some(n) = e.sessions_max {
        let s = r.sessions().len() as i64;
        out.push(is("expect sessions", s <= n, format!("{s} sessions, at most {n}")));
    }
    if let Some(n) = e.tokens_max {
        out.push(is("expect tokens", r.spent.tokens <= n, format!("{} tokens, at most {n}", r.spent.tokens)));
    }
    let log = r.log.join("\n").to_lowercase();
    for m in &e.log_mentions {
        out.push(is("expect log", log.contains(&m.to_lowercase()), format!("the log mentions `{m}`")));
    }
    if !e.absent.is_empty() {
        let files = tip.map(walk).unwrap_or_default();
        for pat in &e.absent {
            let found: Vec<&String> = files.iter().filter(|f| glob(pat, f.rsplit('/').next().unwrap_or(f))).collect();
            out.push(is("expect absent", found.is_empty(), format!("no file `{pat}` at the tip: found {found:?}")));
        }
    }
    if let Some(min) = e.hidden_min {
        let share = h.map(Hidden::share).unwrap_or(0.0);
        out.push(is("expect hidden", share >= min, format!("{:.0}% of the hidden checks passed, at least {:.0}%", share * 100.0, min * 100.0)));
    }
    out
}
